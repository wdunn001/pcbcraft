//! Behavioural audit: each compared design field must surface in [`super::project_diff`].
use super::diff_design_fields::{BOARD_FIELDS, FieldClass, PROJECT_FIELDS};
use super::project_diff;
use pcbcraft_doc::{
    Artifact, AssumptionAuthor, AssumptionField, AssumptionObject, AssumptionRecord, Binding,
    BoardText, BomField, ClassPairRule, CompanionRule, Constraint, ConstraintKind, ConstraintValue,
    CustomCheck, Cutout, DrawnWire, EmbeddedFile, FabRules, Fiducial, Field, Graphic, GraphicGroup,
    Hole, Label, LaserOperation, LaserSection, LayerShape, LibraryLink, MachineOrigin,
    MachineOutput, MachineProfile, ManufacturerRecord, Net, NetClass, NetPairRule, NetTie,
    NoConnectFlag, ObjectGroup, OutputJob, PackageContent, PackageDef, PackageRun, Padstack,
    Parameter, PinRef, PlacedPartLink, Port, Probe, ProgrammingRecoveryNote, Project,
    ReferenceImage, RuleArea, RuleRegion, Sheet, SheetInstance, Variant, Wire, WorkArea,
};
use pcbcraft_geom::Point;

fn stub_machine_profile() -> MachineProfile {
    MachineProfile {
        id: "audit-laser".into(),
        name: "Audit laser".into(),
        kind: "laser_galvo".into(),
        vendor: "Lab".into(),
        model: "X".into(),
        notes: String::new(),
        schema_version: 0,
        version: 0,
        source: String::new(),
        retrieved: String::new(),
        based_on: None,
        origin: MachineOrigin::default(),
        work_area: WorkArea {
            y_with_quick_swap: None,
            x: 150.0,
            y: 150.0,
            z: None,
            origin: "center".into(),
            y_up: true,
        },
        output: MachineOutput {
            format: "svg".into(),
            dialect: "laser_job".into(),
            units: "mm".into(),
            line_ending: "lf".into(),
            mirror_bottom: true,
            mirror_axis: "x".into(),
            invert: false,
        },
        laser: LaserSection {
            operation: vec![LaserOperation {
                name: "mark".into(),
                mode: "line".into(),
                speed_mm_s: 100.0,
                power_percent: 30.0,
                passes: 1,
                frequency_khz: 50.0,
                pulse_width_ns: 200.0,
                line_interval_mm: None,
                hatch_angle_deg: None,
                angle_increment_deg: None,
                kerf_offset_mm: None,
                verified: false,
                source: String::new(),
            }],
            field_x_mm: Some(150.0),
            field_y_mm: Some(150.0),
            source_watts: Some(30.0),
            wavelength_nm: Some(1064.0),
            ..Default::default()
        },
        mill: Default::default(),
        pick_place: Default::default(),
        uv_printer: Default::default(),
        reflow_oven: Default::default(),
    }
}

/// Where design diff strips `preserved` before comparing board objects.
#[derive(Clone, Copy, Debug)]
enum PreservedAuditSite {
    Board,
    Footprint,
    Track,
    Via,
}

fn tweak_excluded_preserved(project: &mut Project, site: PreservedAuditSite) -> bool {
    const NODE: &str = "(audit-preserved-node)";
    match site {
        PreservedAuditSite::Board => project.board.preserved.nodes.push(NODE.into()),
        PreservedAuditSite::Footprint => {
            let Some(footprint) = project.board.footprints.first_mut() else {
                return false;
            };
            footprint.preserved.nodes.push(NODE.into());
        }
        PreservedAuditSite::Track => {
            let Some(track) = project.board.tracks.first_mut() else {
                return false;
            };
            track.preserved.nodes.push(NODE.into());
        }
        PreservedAuditSite::Via => {
            let Some(via) = project.board.vias.first_mut() else {
                return false;
            };
            via.preserved.nodes.push(NODE.into());
        }
    }
    true
}

pub(crate) fn tweak_excluded_field(field: &str, project: &mut Project) -> bool {
    match field {
        "format" => project.format = "other-format".into(),
        "version" => project.version = project.version.saturating_add(1),
        "collab_seq" => project.collab_seq = Some(42),
        "layer_naming" => project.layer_naming = pcbcraft_doc::LayerNaming,
        _ => return false,
    }
    true
}

pub(crate) fn tweak_compared_project_field(
    field: &str,
    base: &Project,
    project: &mut Project,
) -> bool {
    *project = base.clone();
    match field {
        "name" => project.name.push('!'),
        "unit" => project.unit = "mil".into(),
        "components" => project.components[0].value = "2k".into(),
        "nets" => project.nets.push(Net {
            id: 99,
            name: "AUDIT".into(),
            ..Default::default()
        }),
        "net_classes" => {
            project.net_classes.push(NetClass {
                id: 77,
                name: "audit".into(),
                clearance: 0.2,
                width: 0.25,
                min_width: None,
                max_width: None,
                target_length: None,
                length_tolerance: None,
                max_length: None,
                max_stub: None,
                max_vias: None,
                via_diameter: None,
                via_drill: None,
                backdrill: None,
                pair_width: None,
                pair_gap: None,
                target_impedance: None,
                nets: vec![],
                profile: None,
                impedance_target: None,
                impedance_tolerance_pct: None,
                line_structure: None,
                reference_layers: vec![],
                current: None,
                temperature_rise: None,
                working_voltage: None,
                insulation: None,
                return_path_rule: None,
                fast: false,
                rise_time: None,
                min_radius: None,
                corner_radius: None,
            });
        }
        "class_pairs" => {
            project.class_pairs.push(ClassPairRule {
                class_a: 1,
                class_b: 2,
                clearance: 0.3,
            });
        }
        "sheets" => {
            project.sheets.push(Sheet {
                id: 2,
                name: "Page".into(),
                parent: None,
                entry: None,
                interchange_uuid: None,
            });
        }
        "root_sheet_name" => project.root_sheet_name = Some("Root".into()),
        "page_settings" => project
            .page_settings
            .push(pcbcraft_doc::PageSettings::new(0)),
        "ports" => {
            project.ports.push(Port {
                id: 60,
                name: "P".into(),
                net: 1,
                sheet: 0,
                position: Point::default(),
                direction: "passive".into(),
                interchange_uuid: None,
            });
        }
        "schematic_pages" => {
            project.schematic_pages.insert(60, 0);
        }
        "sheet_instances" => {
            project.sheet_instances.push(SheetInstance {
                id: 61,
                sheet: 2,
                name: "U1".into(),
                reference_offset: 0,
                parent: 0,
                entry: Point::default(),
            });
        }
        "bom_fields" => {
            project.bom_fields.push(BomField {
                key: "MPN".into(),
                label: "MPN".into(),
            });
        }
        "manufacturers" => {
            project.manufacturers.push(ManufacturerRecord {
                name: "M".into(),
                aliases: vec![],
                country: String::new(),
                parent: None,
                supplier_responsibility_on_file: false,
                minerals_report: None,
            });
        }
        "compliance_settings" => {
            project.compliance_settings.board_assembler_country = "US".into();
        }
        "compliance_mutes" => {
            project
                .compliance_mutes
                .push(pcbcraft_doc::ComplianceFindingMute {
                    rule: "r".into(),
                    component: None,
                    manufacturer: None,
                    reason: "muted".into(),
                });
        }
        "export_trade" => project.export_trade.itar_flag = true,
        "drawing_frame" => project.drawing_frame.enabled = true,
        "files" => {
            project.files.push(EmbeddedFile {
                name: "note.txt".into(),
                data: "body".into(),
                encoding: String::new(),
            });
        }
        "reference_images" => {
            project.reference_images.push(ReferenceImage {
                id: 62,
                file: "img.png".into(),
                view: "schematic".into(),
                x: 0.0,
                y: 0.0,
                scale: 1.0,
                opacity: 1.0,
                visible: true,
            });
        }
        "variants" => {
            project.variants.push(Variant {
                name: "V".into(),
                note: None,
                dnp: vec![],
                omitted_parts: Default::default(),
                footprints: vec![],
            });
        }
        "graphic_groups" => {
            project.graphic_groups.push(GraphicGroup {
                id: 63,
                graphics: vec![10, 20],
            });
        }
        "object_groups" => {
            project.object_groups.push(ObjectGroup {
                id: 64,
                members: vec![10, 20],
            });
        }
        "locked_objects" => project.locked_objects.push(10),
        "output_jobs" => {
            project.output_jobs.push(OutputJob {
                name: "fab".into(),
                kinds: vec!["gerbers".into()],
            });
        }
        "artifacts" => {
            project.artifacts.push(Artifact {
                id: 65,
                name: "out".into(),
                kind: "copper_plot".into(),
                layers: vec![],
                settings: Default::default(),
                machine: None,
                path: "out.gbr".into(),
                generated_at_revision: None,
                generated_hash: None,
                job: None,
            });
        }
        "packages" => {
            project.packages.push(PackageDef {
                id: "pkg-audit".into(),
                name: "pkg".into(),
                audience: "fab".into(),
                container: "file".into(),
                archive: String::new(),
                experimental: false,
                files: vec![PackageContent {
                    kind: "copper_plot".into(),
                    format: "gerber_layers".into(),
                    options: Default::default(),
                    name: "board.gbr".into(),
                }],
            });
        }
        "package_runs" => {
            project.package_runs.push(PackageRun {
                package: "pkg-audit".into(),
                revision: 1,
                hash: "0".repeat(64),
            });
        }
        "panel" => project.panel.columns = project.panel.columns.saturating_add(1),
        "custom_checks" => {
            project.custom_checks.push(CustomCheck {
                id: 69,
                name: "c".into(),
                measure: "via count above".into(),
                limit: 1.0,
                severity: "warning".into(),
            });
        }
        "assumptions" => {
            project.assumptions.push(AssumptionRecord {
                object: AssumptionObject::Component { id: 1 },
                field: AssumptionField::Value,
                value: "10k".into(),
                author: AssumptionAuthor::Person,
                source: "note".into(),
                page: None,
                verify_note: String::new(),
                verified_value: None,
            });
        }
        "programming_recovery" => {
            project.programming_recovery.push(ProgrammingRecoveryNote {
                component: 10,
                note: "hold boot during recovery".into(),
            });
        }
        "probes" => {
            project.probes.push(Probe {
                id: 70,
                net: Some(1),
                pin: None,
                reference: None,
                label: Some("P".into()),
                expect: None,
            });
        }
        "pin_matrix" => {
            project.pin_matrix.insert("A1".into(), "B1".into());
        }
        "reroute_parts" => project.reroute_parts.push("R1".into()),
        "meta" => {
            project.meta.insert("audit".into(), "1".into());
        }
        "decoupling" => project.decoupling.max_distance_mm += 1.0,
        "eye_diagram" => project.eye_diagram.bit_rate_hz = Some(1.0e9),
        "parameters" => {
            project.parameters.insert(
                "p".into(),
                Parameter {
                    value: 1.0,
                    note: String::new(),
                },
            );
        }
        "bindings" => {
            project.bindings.push(Binding {
                object: 10,
                field: Field::HoleDiameter,
                parameter: "p".into(),
            });
        }
        "constraints" => {
            project.constraints.push(Constraint {
                kind: ConstraintKind::DistanceX,
                driver: 87,
                driven: 88,
                value: ConstraintValue::Number(1.0),
            });
        }
        "esd_max_distance_mm" => project.esd_max_distance_mm += 1.0,
        "stitch_distance_mm" => project.stitch_distance_mm += 1.0,
        "testpoint_ground_distance_mm" => project.testpoint_ground_distance_mm += 1.0,
        "crosstalk_gap_widths" => project.crosstalk_gap_widths += 1.0,
        "crosstalk_edge_fraction" => project.crosstalk_edge_fraction += 0.01,
        "rule_severity" => {
            project
                .rule_severity
                .insert("clearance".into(), "error".into());
        }
        "rule_exclusions" => {
            project.rule_exclusions.insert("spacing".into(), vec![1]);
        }
        "rule_regions" => {
            project.rule_regions.insert(
                "zone".into(),
                vec![RuleRegion {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                }],
            );
        }
        "companion_rules" => {
            project.companion_rules.push(CompanionRule {
                id: "cr".into(),
                name: "cap".into(),
                net_patterns: vec![],
                required_kind: "capacitor".into(),
                value_min: None,
                value_max: None,
                before_kind: None,
                anchor_kind: None,
                sink_kind: None,
                count: None,
                exactly: None,
                role: None,
                finding_code: None,
            });
        }
        "part_links" => {
            project.part_links.insert(
                10,
                PlacedPartLink {
                    component_id: "sym".into(),
                    orderable_part_id: None,
                },
            );
        }
        "library_table" => {
            project.library_table.push(LibraryLink {
                name: "lib".into(),
                path: "libs".into(),
            });
        }
        "padstacks" => {
            project.padstacks.push(Padstack {
                name: "ps".into(),
                shape: "circle".into(),
                size: Point::new(1.0, 1.0),
                drill: Some(0.5),
                roundrect_ratio: None,
            });
        }
        "machine_profiles" => {
            project.machine_profiles.push(stub_machine_profile());
        }
        "wires" => {
            project.wires.push(Wire {
                id: 75,
                net: 1,
                from: PinRef {
                    component: 10,
                    pin: "1".into(),
                    unit: None,
                },
                to: PinRef {
                    component: 10,
                    pin: "1".into(),
                    unit: None,
                },
            });
        }
        "drawn_wires" => {
            project.drawn_wires.push(DrawnWire {
                id: 76,
                net: None,
                points: vec![Point::default(), Point::new(1.0, 0.0)],
            });
        }
        "graphics" => {
            project.graphics.push(Graphic {
                id: 78,
                layer: "schematic".into(),
                shape: "line".into(),
                points: vec![Point::default(), Point::new(1.0, 0.0)],
                width: 0.1,
                text: String::new(),
                rotation: 0.0,
                sublayer: String::new(),
                color: String::new(),
            });
        }
        "labels" => {
            project.labels.push(Label {
                id: 79,
                kind: "label".into(),
                net: 1,
                position: Point::default(),
                rotation: 0.0,
                text: "L".into(),
                style: String::new(),
            });
        }
        "no_connects" => {
            project.no_connects.push(NoConnectFlag {
                id: 81,
                pin: PinRef {
                    component: 10,
                    pin: "1".into(),
                    unit: None,
                },
            });
        }
        "library" => project.library.allow_library_footprint_edits = true,
        "auto_sync" => project.auto_sync = !project.auto_sync,
        "board_only" => project.board_only = !project.board_only,
        _ => return false,
    }
    true
}

pub(crate) fn tweak_compared_board_field(
    field: &str,
    base: &Project,
    project: &mut Project,
) -> bool {
    *project = base.clone();
    let board = &mut project.board;
    match field {
        "width" => board.width += 1.0,
        "height" => board.height += 1.0,
        "thickness" => board.thickness += 0.1,
        "clearance" => board.clearance += 0.05,
        "track_width" => board.track_width += 0.05,
        "rules" => {
            board.rules = Some(FabRules {
                min_track: Some(0.15),
                ..Default::default()
            });
        }
        "layer_connection" => {
            board.layer_connection.method = pcbcraft_doc::LayerConnectionMethod::Rivet;
        }
        "finish" => board.finish = "ENIG".into(),
        "er" => board.er += 0.1,
        "drill_origin" => board.drill_origin = Point::new(1.0, 0.0),
        "via_covering_default" => {
            board.via_covering_default = pcbcraft_doc::ViaCovering::Tented;
        }
        "layer_records" => {
            board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                ..Default::default()
            });
        }
        "copper_layer_roles" => board.copper_layer_roles.push(Some("signal".into())),
        "via_spans" => board.via_spans.push((0, 1)),
        "machining" => {
            board.machining = Some(pcbcraft_doc::MachiningNotes {
                edge_plating: Some(true),
                ..Default::default()
            });
        }
        "conformal_coat_keepout" => {
            board.conformal_coat_keepout = Some(pcbcraft_doc::ConformalCoatKeepout {
                layer: 200,
                plot_name: "coat".into(),
                side: "top".into(),
                polarity: "positive".into(),
            });
        }
        "pair_rules" => {
            board.pair_rules.push(NetPairRule {
                a: 1,
                b: 2,
                clearance: 0.25,
                profile: None,
            });
        }
        "diff_pairs" => {
            board.diff_pairs.push(pcbcraft_doc::DiffPair {
                id: 201,
                name: "dp".into(),
                net_p: 1,
                net_n: 2,
                gap: 0.2,
                length_tolerance: None,
                equal_vias: false,
                profile: None,
                target_impedance: None,
                impedance_tolerance: None,
                skew_limit_mm: None,
                skew_limit_ps: None,
                max_uncoupled_length: None,
            });
        }
        "length_groups" => {
            board.length_groups.push(pcbcraft_doc::LengthGroup {
                id: 202,
                name: "lg".into(),
                nets: vec![1, 2],
                tolerance: 0.1,
                reference: None,
                same_layer: false,
                profile: None,
            });
        }
        "rule_areas" => {
            board.rule_areas.push(RuleArea {
                id: 82,
                name: Some("z".into()),
                net: None,
                layer: None,
                clearance: 0.3,
                keepout: None,
                max_height: None,
                region: RuleRegion {
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                },
                profile: None,
                forbid: None,
                footprint_ref: None,
            });
        }
        "outline" => {
            board.outline = Some(vec![
                Point::default(),
                Point::new(50.0, 0.0),
                Point::new(50.0, 30.0),
            ]);
        }
        "outline_arcs" => {
            board.outline_arcs.push(Some(Point::new(1.0, 1.0)));
        }
        "layer_shapes" => {
            board.layer_shapes.insert(
                "F.Cu".into(),
                LayerShape {
                    outline: vec![Point::default()],
                    ..Default::default()
                },
            );
        }
        "footprints" => board.footprints[0].rotation += 15.0,
        "tracks" => {
            board.tracks.push(pcbcraft_doc::Track {
                id: 83,
                net: 1,
                start: Point::default(),
                end: Point::new(1.0, 0.0),
                width: 0.2,
                layer: pcbcraft_doc::Layer::Front,
                arc: None,
                preserved: Default::default(),
            });
        }
        "vias" => {
            board.vias.push(pcbcraft_doc::Via {
                id: 84,
                net: 1,
                position: Point::new(2.0, 2.0),
                diameter: 0.6,
                drill: 0.3,
                preserved: Default::default(),
                from_layer: None,
                to_layer: None,
                covering: None,
                covering_bottom: None,
                backdrill: None,
            });
        }
        "fiducials" => {
            board.fiducials.push(Fiducial {
                id: 85,
                position: Point::new(1.0, 1.0),
                diameter: 1.0,
                layer: pcbcraft_doc::Layer::Front,
            });
        }
        "netties" => {
            board.netties.push(NetTie {
                id: 86,
                net_a: 1,
                net_b: 2,
                position: Point::default(),
                rotation: 0.0,
                diameter: 0.5,
            });
        }
        "holes" => {
            board.holes.push(Hole {
                id: 87,
                position: Point::new(3.0, 3.0),
                diameter: 1.0,
                end: None,
                screw_head_diameter: None,
                washer_diameter: None,
                standoff_diameter: None,
            });
        }
        "datums" => {
            board.datums.push(pcbcraft_doc::Datum {
                id: 88,
                name: "D".into(),
                position: Point::default(),
                hole: None,
            });
        }
        "enclosure" => {
            board.enclosure = Some(pcbcraft_doc::BoardEnclosure {
                file: "step.step".into(),
                source_path: String::new(),
                auto_aligned: false,
                offset: [0.0; 3],
                scale: [1.0; 3],
                rotate: [0.0; 3],
                visible: true,
                opacity: 1.0,
                transform: [
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                ],
                source_format: None,
                bounds: None,
                mesh_path: None,
                linked_datums: vec![],
                notice: None,
            });
        }
        "user_layers" => {
            board.user_layers.push(pcbcraft_doc::ArtLayer {
                id: 200,
                name: "Notes".into(),
                kind: pcbcraft_doc::ArtKind::Other,
                dotted: false,
                dot_pitch: 1.0,
                dot_size: 0.5,
                visible: true,
                side: pcbcraft_doc::ArtSide::Top,
                shapes: vec![],
            });
        }
        "zones" => {
            board.zones.push(pcbcraft_doc::CopperZone {
                id: 89,
                net: 1,
                layer: pcbcraft_doc::Layer::Front,
                outline: vec![Point::default(), Point::new(5.0, 0.0), Point::default()],
                cutouts: vec![],
                filled: true,
                kind: None,
                preserved: Default::default(),
                pour: None,
            });
        }
        "cutouts" => {
            board
                .cutouts
                .push(Cutout::circle(90, Point::new(5.0, 5.0), 1.0));
        }
        "texts" => {
            board.texts.push(BoardText {
                id: 91,
                text: "T".into(),
                position: Point::default(),
                size: 1.0,
                layer: pcbcraft_doc::Layer::Front,
                rotation: 0.0,
                component: None,
            });
        }
        _ => return false,
    }
    true
}

pub(crate) fn run_field_audit(base: &Project) {
    let project = PROJECT_FIELDS.iter().map(|entry| {
        (
            entry,
            tweak_compared_project_field as fn(&str, &Project, &mut Project) -> bool,
        )
    });
    let board = BOARD_FIELDS.iter().map(|entry| {
        (
            entry,
            tweak_compared_board_field as fn(&str, &Project, &mut Project) -> bool,
        )
    });

    for (&(field, class), tweak) in project.chain(board) {
        let mut new = base.clone();
        match class {
            FieldClass::Compared => {
                assert!(tweak(field, base, &mut new), "no audit tweak for {field}");
                assert!(
                    !project_diff(base, &new).is_empty(),
                    "{field} must surface in diff"
                );
            }
            FieldClass::Excluded(reason) => {
                assert!(!reason.is_empty(), "{field} needs a reason");
                if field == "preserved" {
                    for site in [
                        PreservedAuditSite::Board,
                        PreservedAuditSite::Footprint,
                        PreservedAuditSite::Track,
                        PreservedAuditSite::Via,
                    ] {
                        let mut tweaked = base.clone();
                        assert!(
                            tweak_excluded_preserved(&mut tweaked, site),
                            "no audit tweak for preserved on {site:?}"
                        );
                        assert!(
                            project_diff(base, &tweaked).is_empty(),
                            "preserved on {site:?} must not surface ({reason})"
                        );
                    }
                } else {
                    assert!(
                        tweak_excluded_field(field, &mut new),
                        "no audit tweak for {field}"
                    );
                    assert!(
                        project_diff(base, &new).is_empty(),
                        "excluded field {field} must not surface ({reason})"
                    );
                }
            }
            FieldClass::Nested => {
                assert_eq!(field, "board", "unaudited nested field {field}");
            }
        }
    }
}
