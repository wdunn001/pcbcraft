//! Canonical project data. No UI or protocol dependencies.
//!
//! Types here are the saved design: components, nets, schematic objects, the
//! board, settings and the embedded library. Stored coordinates are millimetres
//! unless a field says otherwise.
//!
//! # Rules
//! - Object ids are unique and never 0.
//! - `Project::validate` rejects a design that breaks a bound before a command commits.
//! - Unknown source trees stay in `PreservedSource` and write back on export.
//!
//! # Dependencies
//! - crates/geom/src/lib.rs
//! - crates/library/src/lib.rs
mod backdrill;
pub use backdrill::{BACKDRILL_MAX_MM, BackDrill, BackDrillFrom};
mod probe;
pub use probe::{MAX_PROBE_LABEL, MAX_PROBE_VOLTS, MAX_PROBES, Probe, ProbeExpect, plain_volts};
mod test_point;
pub use test_point::{
    EXPECTED_READING_FIELD, component_is_test_point, is_test_point_kind,
    parse_expected_reading_volts,
};
mod compliance;
mod compliance_list;
mod component_kind;
mod constraint;
mod drawing_frame;
mod export_trade;
mod eye_diagram;
mod fab;
mod interface_profile;
mod layer_connection;
mod layer_names;
mod layer_shape;
mod machine_profile;
mod material;
mod net_members;
mod net_merge;
mod part_record_height;
mod power_port;
mod schematic_connections;
mod schematic_wiring;
mod wire_follow;
mod wire_repair;
pub use net_merge::NetMerge;
pub use schematic_wiring::{SchematicWiringBreak, schematic_wiring_breaks};
pub use wire_repair::WiringRepair;
/// True when `at` sits on a vertex of a drawn wire of `net`, where a junction
/// dot may be.
pub fn junction_on_wire_vertex(project: &Project, net: Id, at: Point) -> bool {
    project
        .drawn_wires
        .iter()
        .any(|w| w.net == Some(net) && w.points.iter().any(|q| q.distance(at) < 0.05))
}
mod corner;
mod cutout;
mod net_properties;
mod outline;
pub use constraint::{Constraint, ConstraintKind, ConstraintValue, MAX_CONSTRAINTS, driven_target};
pub use corner::{chamfer_leg_of, chamfered_outline, default_corner_leg};
mod assumption;
mod package_def;
mod panel;
mod placement_machine;
pub mod programming;
pub mod regulator;
mod sheet_instances;
mod sourcing;
mod track_shape;
mod vendor_handoff;
mod via_protection;
pub use assumption::{
    AssumptionAuthor, AssumptionField, AssumptionObject, AssumptionRecord, AssumptionState,
    MAX_ASSUMPTION_NOTE, MAX_ASSUMPTION_SOURCE, MAX_ASSUMPTION_VALUE,
    MAX_ASSUMPTION_VERIFIED_VALUE, MAX_ASSUMPTIONS, field_value, validate_object_field,
};
pub use compliance::{
    Compliance, ComplianceFindingMute, ComplianceOrgRole, ComplianceProjectSettings,
    CountryOfOrigin, Declaration, DeclarationSource, DeclarationSourceKind, DeclarationStatus,
    DeclaredSubstance, MAX_ALIASES, MAX_COMPLIANCE_LINK, MAX_COMPLIANCE_MARKETS,
    MAX_COMPLIANCE_MUTE_REASON, MAX_COMPLIANCE_MUTES, MAX_COMPLIANCE_RULE_SETS,
    MAX_COMPLIANCE_TEXT, MAX_DECLARATIONS, MAX_MANUFACTURER_NAME, MAX_MANUFACTURERS,
    MAX_SUBSTANCES, ManufacturerRecord, MineralsReportOnFile, OriginInterpretation, PartRole,
    RadioGrant, RadioGrantKind, apply_listing_declarations, date_le, normalize_manufacturer_name,
    part_role_text, valid_date,
};
pub use compliance_list::*;
pub use component_kind::{
    COMPONENT_KIND_SLUGS, DECOUPLING_EXCLUDED_KINDS, allowed_kinds_message,
    assign_kind_from_library, is_ic_like_kind, is_valid_component_kind, kind_matches,
    parse_component_kind, validate_component_kinds,
};
pub use cutout::{CUTOUT_CHORD_ERROR, Cutout, CutoutShape, MAX_CUTOUT_POINTS};
pub use drawing_frame::{
    DrawingFrame, MAX_LOGO_TEXT, MAX_TITLE_BLOCK_FIELDS, MAX_TITLE_BLOCK_LABEL,
    MAX_TITLE_BLOCK_TEMPLATE, PAGE_SIZES, TitleBlockField, known_page_size, page_size_mm,
    sheet_page_numbers,
};
pub use export_trade::{ExportTradeSettings, MAX_HTS_PREFIX, MAX_TARIFF_ROWS, TariffExposureRow};
pub use eye_diagram::{
    EYE_DIAGRAM_MAX_BIT_RATE_HZ, EYE_DIAGRAM_MIN_BIT_RATE_HZ, EyeDiagramSettings,
};
pub use fab::{ClassPairRule, FAB_PRESET_NAMES, FabPreset, FabRules, fab_preset, fab_preset_list};
pub use interface_profile::*;
pub use layer_connection::{LayerConnection, LayerConnectionMethod};
pub use layer_names::LayerNaming;
pub use layer_shape::{LayerRef, LayerShape, rectangle_outline};
pub use machine_profile::*;
pub use material::{MATERIALS, Material, material};
pub use net_members::{LayerMembers, NetMembers, PadMember, PinMember, ViaMember};
pub use net_properties::{
    IMPEDANCE_TARGET_MAX_OHM, IMPEDANCE_TARGET_MIN_OHM, IMPEDANCE_TOLERANCE_MAX_PCT,
    INSULATION_CLASSES, LINE_STRUCTURES, MAX_REFERENCE_LAYERS, RETURN_PATH_RULES, validate_current,
    validate_impedance_target, validate_impedance_tolerance_pct, validate_insulation,
    validate_line_structure, validate_reference_layers, validate_return_path_rule,
    validate_temperature_rise, validate_working_voltage,
};
pub use outline::{
    MIN_ARC_SAGITTA, MOVE_SIDE_BOUNDS, MOVE_SIDE_CROSS, MOVE_SIDE_INVALID, ShapeEdges,
    VALIDATION_CHORD_ERROR, arc_after_move, arc_chord_worst_error, arc_polyline, arc_sagitta,
    flatten_outline, move_side, move_side_art, outline_extent, refine_outline_arcs, remove_corner,
    remove_corner_art, segment_arc, side_offset, validate_outline_arcs,
};
pub use package_def::{
    MAX_PACKAGE_CONTENTS, MAX_PROJECT_PACKAGES, PACKAGE_CONTAINERS, PACKAGE_TOKENS, PackageContent,
    PackageDef, PackageRun, check_template, validate_packages,
};
pub use panel::{
    PanelCopy, PanelGrid, PanelLayout, PanelSeparation, PanelSettings, board_copy_size,
    panel_layout, panel_layout_from_grid, panel_layout_with_settings,
};
pub use placement_machine::*;
pub use programming::{
    BootPinLine, LoadingInterfaceLine, LoadingPinLine, MAX_PROGRAMMING_RECOVERY_NOTE,
    MAX_PROGRAMMING_RECOVERY_NOTES, ProgrammingDetail, ProgrammingRecoveryNote, boot_pin_lines,
    is_programmable_kind, loading_connection_reachable, loading_interface_lines,
    programming_detail,
};
pub use regulator::*;
pub use sheet_instances::{
    MAX_INSTANCE_NAME, MAX_REFERENCE_OFFSET, MAX_SHEET_INSTANCES, SheetInstance, allocate_id,
    collapse_instance, expand_instance, reference_with_offset, validate_sheet_instances,
};
pub use sourcing::{
    MAX_ALTERNATES, MAX_SOURCING_TEXT, MAX_SOURCING_URL, MAX_SUPPLIER_URL, MAX_SUPPLIERS,
    PartAlternate, SUPPLIER_KEY_PREFIX, Sourcing, SupplierPart, lifecycle_text, packaging_text,
};
pub use track_shape::{
    DEFAULT_CORNER_RADIUS_WIDTH_FACTOR, TEARDROPS_DEFAULT_CLASS3, TrackArcExport,
    TrackCornerFillet, arc_chord_count, flatten_arc, net_class_corner_radius, track_corner_fillet,
};
pub use vendor_handoff::{
    MarketplaceSettings, VENDOR_HANDOFF_SCHEMA_VERSION, VendorAdapterDescriptor, VendorAdapterMode,
    VendorHandoffInstanceCapabilities, VendorHandoffModuleSettings, VendorQuoteFileEntry,
    VendorQuoteHandoffManifest, VendorQuoteSettings, fixture_upload_adapter,
    fixture_upload_archive, fixture_upload_manifest,
};
pub use via_protection::{ViaProtectionType, protection_for_faces, protection_type};
/// Verbatim interchange subtrees kept for export when the native model has no
/// field for them yet. Bounds match epic import research caps.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct PreservedSource {
    /// The kept subtrees, each the exact source text of one node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}

impl PreservedSource {
    /// Most subtrees one object keeps.
    pub const MAX_NODES: usize = 256;
    /// Most bytes of kept text one object holds.
    pub const MAX_BYTES: usize = 1024 * 1024;

    /// True when nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Total bytes of kept text.
    pub fn byte_len(&self) -> usize {
        self.nodes.iter().map(String::len).sum()
    }

    /// Keep the source text in `span`; errors when a per-object limit is hit.
    pub fn push_span(&mut self, source: &str, span: std::ops::Range<usize>) -> Result<(), String> {
        if self.nodes.len() >= Self::MAX_NODES {
            return Err("preserved node limit reached for one object".into());
        }
        let slice = source
            .get(span.clone())
            .ok_or_else(|| "preserved span out of range".to_string())?;
        if slice.len() + self.byte_len() > Self::MAX_BYTES {
            return Err("preserved byte limit reached for one object".into());
        }
        self.nodes.push(slice.to_owned());
        Ok(())
    }

    /// True when both per-object limits hold.
    pub fn valid(&self) -> bool {
        self.nodes.len() <= Self::MAX_NODES && self.byte_len() <= Self::MAX_BYTES
    }
}

/// Most bytes of kept source text one project holds in total.
pub const MAX_PRESERVED_PROJECT_BYTES: usize = 8 * 1024 * 1024;

/// Zone pour computation and keepout helpers for copper fills.
pub mod fill;
pub mod firmware_design;
pub mod keepout;
/// Re-exports used by rules and export when computing or inspecting zone pour.
pub use fill::{
    KeepoutHit, KeepoutKind, ZoneFill, keepout_hits, layer_obstacles, zone_fill, zone_fills,
};
pub use keepout::{KeepoutShape, keepout_shapes, keepout_to_footprint};
use pcbcraft_geom::{Point, point_segment, polygon_boundary_distance, positive};
use pcbcraft_library::PadShape;
use serde::de::{self, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Opaque numeric id shared by every object in a project.
pub type Id = u64;
/// Default cap on how many entries one bounded collection on a project may hold.
pub const MAX_ITEMS: usize = 2048;
/// Most objects of every kind one project may hold; real multilayer boards
/// carry several thousand tracks and vias.
pub const MAX_OBJECTS: usize = 16384;

/// Schematic copy of one physical pin on a multi-unit symbol.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PinAppearance {
    /// Schematic unit that draws this copy (1 through 32).
    pub unit: u32,
    /// Pin anchor in the symbol local frame, in millimetres.
    pub offset: Point,
    /// Facing angle in degrees when the library supplies one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<f64>,
}
/// One pin on a component symbol with schematic placement and optional net tie.
///
/// # Rules
/// - `electrical_type` must be one of [`PIN_ELECTRICAL_TYPES`] for ERC matrices.
/// - `net`, when set, must refer to an existing net id after project validation.
///
/// # Dependencies
/// - crates/geom/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pin {
    /// Pin number string as shown on the symbol (not necessarily numeric).
    pub number: String,
    /// Pin name from the library or edited on the schematic.
    pub name: String,
    /// Pin anchor in the component local frame, in millimetres.
    pub offset: Point,
    /// Net id when the pin is wired; none when floating.
    pub net: Option<Id>,
    /// ERC electrical type, such as `passive` or `power_in`.
    #[serde(default = "passive")]
    pub electrical_type: String,
    /// Facing angle in degrees when the library supplies one.
    #[serde(default)]
    pub direction: Option<f64>,
    /// Schematic unit that owns this pin copy (1 through 32).
    #[serde(default = "first_unit")]
    pub unit: u32,
    /// Extra schematic copies of this physical pin on other units.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub appearances: Vec<PinAppearance>,
}
impl Default for Pin {
    /// A passive pin numbered 1 on the first unit, a valid starting point.
    fn default() -> Self {
        Self {
            number: "1".into(),
            name: String::new(),
            offset: Point::default(),
            net: None,
            electrical_type: "passive".into(),
            direction: None,
            unit: 1,
            appearances: Vec::new(),
        }
    }
}
impl Pin {
    /// Local offset and facing for one schematic unit copy of this pin.
    pub fn geometry_at(&self, unit: u32) -> Option<(Point, Option<f64>)> {
        if self.unit == unit {
            Some((self.offset, self.direction))
        } else {
            self.appearances
                .iter()
                .find(|a| a.unit == unit)
                .map(|a| (a.offset, a.direction))
        }
    }
}
fn first_unit() -> u32 {
    1
}
fn poured() -> bool {
    true
}
/// Placement of one extra schematic unit for a multi-unit symbol.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct SymbolUnitPlacement {
    /// Unit index this placement applies to (not the primary unit).
    pub unit: u32,
    /// Unit origin on the sheet, in millimetres.
    pub position: Point,
    /// Rotation in degrees around the unit origin.
    pub rotation: f64,
}
fn passive() -> String {
    "passive".into()
}
/// Pin electrical types recognised by ERC and schematic validation.
pub const PIN_ELECTRICAL_TYPES: [&str; 12] = [
    "bidirectional",
    "free",
    "input",
    "no_connect",
    "open_collector",
    "open_emitter",
    "output",
    "passive",
    "power_in",
    "power_out",
    "tri_state",
    "unspecified",
];
/// Sorted pair key for one cell of the pin-type connection matrix.
pub fn pin_matrix_key(type_a: &str, type_b: &str) -> String {
    if type_a <= type_b {
        format!("{type_a}|{type_b}")
    } else {
        format!("{type_b}|{type_a}")
    }
}
/// Default ERC level for a pin-type pair: `"ok"`, `"warning"`, or `"error"`.
pub fn default_pin_matrix_level(type_a: &str, type_b: &str) -> &'static str {
    let (a, b) = if type_a <= type_b {
        (type_a, type_b)
    } else {
        (type_b, type_a)
    };
    if a == "no_connect" || b == "no_connect" {
        return "error";
    }
    match (a, b) {
        ("output", "output") => "error",
        ("output", "power_out") => "error",
        ("power_out", "power_out") => "error",
        ("open_emitter", "power_out") => "error",
        ("input", "input") => "warning",
        ("output", "tri_state") => "warning",
        ("open_collector", "power_out") => "warning",
        ("bidirectional", "power_out") => "warning",
        _ => "ok",
    }
}
/// Library symbol definition embedded on a component.
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LibrarySymbol {
    /// Source library name the definition was copied from.
    pub library: String,
    /// Active schematic unit within the symbol definition.
    pub unit: u32,
    /// Geometry and pin template for drawing and ERC.
    pub definition: pcbcraft_library::SymbolDefinition,
}
/// Library footprint definition embedded on a component.
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LibraryFootprint {
    /// Source library name the footprint was copied from.
    pub library: String,
    /// Pad and outline geometry for the board view.
    pub definition: pcbcraft_library::FootprintDefinition,
}
/// One schematic part with identity, pins and optional library embeds.
///
/// # Rules
/// - `id` must be unique among components, footprints and other top-level objects.
/// - `Project::validate` checks pin nets. It checks `sheet` only for sheet instance copies.
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Component {
    /// Stable object id within the project.
    pub id: Id,
    /// Designator shown on the schematic, such as `R1`.
    pub reference: String,
    /// Value field, such as a part value or device name.
    pub value: String,
    /// Component kind slug used for ERC and BOM grouping.
    pub kind: String,
    /// Symbol origin on the sheet, in millimetres.
    pub position: Point,
    /// Symbol rotation in degrees.
    pub rotation: f64,
    /// Pins belonging to this component.
    pub pins: Vec<Pin>,
    /// Extra unit placements when the symbol has multiple bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub units: Vec<SymbolUnitPlacement>,
    /// Embedded symbol when the part draws from a library definition.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_symbol: Option<LibrarySymbol>,
    /// Embedded footprint when the part has board pads from a library.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub library_footprint: Option<LibraryFootprint>,
    /// Project-library part this component references, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<Id>,
    /// Free-form component properties, such as a datasheet link, a manufacturer
    /// or an orderable part number. Keys are unique per component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<ComponentField>,
    /// When false the part is left out of the bill and grouped BOM exports.
    #[serde(
        default = "default_inclusion_yes",
        skip_serializing_if = "inclusion_flag_is_default",
        rename = "in_bom"
    )]
    pub include_in_bom: bool,
    /// When false the part is left out of pick-and-place and machine placement exports.
    #[serde(
        default = "default_inclusion_yes",
        skip_serializing_if = "inclusion_flag_is_default",
        rename = "in_placement"
    )]
    pub include_in_placement: bool,
    /// Typed sourcing facts: manufacturer, part number, description, supplier numbers
    /// and quick compliance flags. Empty records are not saved. See `sourcing.rs`.
    #[serde(default, skip_serializing_if = "Sourcing::is_empty")]
    pub sourcing: Sourcing,
    /// Typed compliance: country of origin, product role, dated declarations and substances.
    #[serde(default, skip_serializing_if = "Compliance::is_empty")]
    pub compliance: Compliance,
    /// The schematic sheet this component belongs to. Sheet 0 is the implicit
    /// root page that every design starts with.
    #[serde(default, skip_serializing_if = "is_root_sheet")]
    pub sheet: Id,
    /// The sheet instance that materialized this part, when it is a copy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<Id>,
    /// The template part this copy was made from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prototype: Option<Id>,
}
impl Default for Component {
    /// An unplaced integrated circuit with one passive pin, a valid starting point.
    fn default() -> Self {
        Self {
            id: 0,
            reference: String::new(),
            value: String::new(),
            kind: "ic".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![Pin::default()],
            units: Vec::new(),
            library_symbol: None,
            library_footprint: None,
            part: None,
            fields: Vec::new(),
            include_in_bom: true,
            include_in_placement: true,
            sourcing: Sourcing::default(),
            compliance: Compliance::default(),
            sheet: 0,
            instance: None,
            prototype: None,
        }
    }
}
fn default_inclusion_yes() -> bool {
    true
}
fn inclusion_flag_is_default(v: &bool) -> bool {
    *v
}
fn is_root_sheet(id: &Id) -> bool {
    *id == 0
}
/// A named schematic page. Every component belongs to exactly one sheet;
/// sheet 0 is the implicit root page and is not listed here.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// Sheet id; must be unique among listed sheets and match components using it.
    pub id: Id,
    /// Page title shown in the hierarchy and title block.
    pub name: String,
    /// Parent page in the hierarchy, when this page is shown as a child box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<Id>,
    /// Where the child page box sits on the parent page, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<Point>,
    /// Interchange file uuid for hierarchy round-trip, when present in the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interchange_uuid: Option<String>,
}
/// The settings of one schematic page that are not drawn objects: its title
/// block fields, whether the title block shows, and the defaults new graphics
/// on the page start with. A page with no record uses the defaults of
/// [`PageSettings::new`] and the project metadata for its title block.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PageSettings {
    /// The page these settings belong to; 0 is the Main page.
    pub sheet: Id,
    /// The title an older file stored here. The page name is the one title of a page now, so
    /// this is read from old files, adopted by [`Project::adopt_legacy_page_titles`] and never
    /// written back.
    #[serde(default, rename = "title", skip_serializing)]
    pub legacy_title: String,
    /// The version of this sheet, such as `B` or `2.1`; printed in the title block.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision: String,
    /// Empty falls back to the project metadata `date`, then today.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// A standard paper size such as `A4`; empty picks the smallest that fits.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub size: String,
    /// The company or person the design belongs to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub company: String,
    /// Who drew this sheet.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub drawn_by: String,
    /// True when the page draws no title block.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub title_hidden: bool,
    /// Stroke width in millimetres new graphics on this page start with.
    #[serde(default = "default_page_line_width")]
    pub line_width: f64,
    /// Text height in millimetres new sheet notes on this page start with.
    #[serde(default = "default_page_text_size")]
    pub text_size: f64,
    /// Stroke colour `#rrggbb` new graphics start with; empty is the theme ink.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub line_color: String,
}
fn default_page_line_width() -> f64 {
    0.25
}
fn default_page_text_size() -> f64 {
    2.5
}
impl PageSettings {
    /// Settings with every field at its default for page `sheet`.
    pub fn new(sheet: Id) -> Self {
        Self {
            sheet,
            legacy_title: String::new(),
            revision: String::new(),
            date: String::new(),
            size: String::new(),
            company: String::new(),
            drawn_by: String::new(),
            title_hidden: false,
            line_width: default_page_line_width(),
            text_size: default_page_text_size(),
            line_color: String::new(),
        }
    }
}
/// One named property on a component. A blank value is still a real property:
/// it says the key applies to this component and has not been filled in.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ComponentField {
    /// Property name, unique on the component, 1 to 64 bytes.
    pub key: String,
    /// Property text, at most 256 bytes. A blank value is allowed.
    pub value: String,
}
/// Legacy component property that keeps a part out of the bill of materials.
/// Prefer `component.set_in_bom`; this field is still honoured on load.
pub const BOM_EXCLUDE_FIELD: &str = "Exclude from BOM";
/// Footprint name prefixes of items that are only copper or a hole.
const BARE_PAD_FOOTPRINTS: [&str; 6] = [
    "Fiducial",
    "MountingHole",
    "MountingPad",
    "TestPoint_Pad",
    "TestPoint_THTPad",
    "TestPoint_Plated",
];
impl Component {
    /// True for a bare pad, test point, mounting pad or fiducial: copper or a hole on the
    /// board with nothing to buy or mount.
    ///
    /// # Rules
    /// - It is the test point kind, or its footprint has one of the bare pad names.
    /// - A maker, a maker's part number, a declared body or a 3D model makes it a part.
    pub fn is_bare_pad(&self) -> bool {
        let definition = self.library_footprint.as_ref().map(|l| &l.definition);
        let bare = self.kind == "test_point"
            || definition.is_some_and(|d| {
                BARE_PAD_FOOTPRINTS
                    .iter()
                    .any(|prefix| d.name.starts_with(prefix))
            });
        bare && self.mpn().is_empty()
            && self.manufacturer().is_empty()
            && self.field("body").is_none()
            && definition.is_none_or(|d| d.model.is_none() && d.box_body.is_none())
    }
    /// True when the part is included in BOM exports (variants may still omit it).
    pub fn in_bom(&self) -> bool {
        if !self.include_in_bom || self.is_bare_pad() {
            return false;
        }
        !self
            .field(BOM_EXCLUDE_FIELD)
            .is_some_and(|v| v.eq_ignore_ascii_case("yes"))
    }
    /// True when a `DNP` or `exclude from bom` property marks the part left off assembly.
    pub fn field_marks_left_off(&self) -> bool {
        self.fields.iter().any(|f| {
            let name = f.key.to_lowercase();
            (name == "dnp" || name == "exclude from bom")
                && matches!(
                    f.value.trim().to_lowercase().as_str(),
                    "yes" | "y" | "true" | "x" | "dnp" | "1"
                )
        })
    }
    /// True when the part is included in placement exports (variants may still omit it).
    pub fn in_placement(&self) -> bool {
        self.include_in_placement && !self.is_bare_pad()
    }
    /// Value of a named component property, if the component carries it.
    pub fn field(&self, key: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|f| f.key == key)
            .map(|f| f.value.as_str())
    }
    /// Schematic position and rotation of one unit of a multi-unit symbol.
    ///
    /// # Rules
    /// - The primary unit uses this component's `position` and `rotation`.
    /// - Other units look up `units`. A missing placement returns `None`.
    /// - With no library symbol, unit 1 is the primary unit.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs
    pub fn unit_placement(&self, unit: u32) -> Option<(Point, f64)> {
        if unit == self.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1) {
            Some((self.position, self.rotation))
        } else {
            self.units
                .iter()
                .find(|u| u.unit == unit)
                .map(|u| (u.position, u.rotation))
        }
    }
    /// Rendering views share the package ID and physical pin/net identity.
    pub fn schematic_views(&self) -> Vec<Component> {
        let mut views = vec![];
        for unit in std::iter::once(self.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1))
            .chain(self.units.iter().map(|u| u.unit))
        {
            if let Some((position, rotation)) = self.unit_placement(unit) {
                let mut view = self.clone();
                view.position = position;
                view.rotation = rotation;
                view.pins = self.pins_for_schematic_unit(unit);
                view.units.clear();
                if let Some(s) = &mut view.library_symbol {
                    s.unit = unit;
                }
                if !self.units.is_empty() {
                    let suffix = if unit <= 26 {
                        char::from_u32(64 + unit)
                            .map(|c| c.to_string())
                            .unwrap_or_else(|| unit.to_string())
                    } else {
                        unit.to_string()
                    };
                    view.reference = format!("{}{suffix}", self.reference);
                }
                views.push(view);
            }
        }
        views
    }
    fn pins_for_schematic_unit(&self, unit: u32) -> Vec<Pin> {
        self.pins
            .iter()
            .filter_map(|p| {
                if p.unit == unit {
                    let mut copy = p.clone();
                    copy.appearances.clear();
                    Some(copy)
                } else {
                    p.geometry_at(unit).map(|(offset, direction)| Pin {
                        number: p.number.clone(),
                        name: p.name.clone(),
                        offset,
                        net: p.net,
                        electrical_type: p.electrical_type.clone(),
                        direction,
                        unit,
                        appearances: vec![],
                    })
                }
            })
            .collect()
    }
    /// World position of a physical pin, optionally on one schematic unit copy.
    pub fn pin_world_position(&self, number: &str, unit: Option<u32>) -> Option<Point> {
        let pin = self.pins.iter().find(|p| p.number == number)?;
        let unit = unit.unwrap_or(pin.unit);
        let (offset, _) = pin.geometry_at(unit)?;
        self.unit_placement(unit)
            .map(|(position, rotation)| position.offset(offset.rotate(-rotation)))
    }
    /// Local drawing extents used for selection and labels, independent of the renderer.
    pub fn drawing_points(&self) -> Vec<Point> {
        let unit = self.library_symbol.as_ref().map(|s| s.unit).unwrap_or(1);
        let mut points: Vec<Point> = self
            .pins
            .iter()
            .filter_map(|p| p.geometry_at(unit).map(|(offset, _)| offset))
            .collect();
        if let Some(library) = &self.library_symbol {
            for graphic in library
                .definition
                .graphics
                .iter()
                .filter(|g| (g.unit == 0 || g.unit == unit) && g.body_style <= 1)
            {
                points.extend(graphic.primitive.path_points());
            }
        } else {
            points.extend([Point::new(-3.0, -2.0), Point::new(3.0, 2.0)]);
        }
        points
    }
    /// World position of pin `number` on the unit that owns that pin.
    ///
    /// # Rules
    /// - Calls `pin_world_position` with no unit override.
    /// - Returns `None` when the pin or its unit placement is missing.
    ///
    /// # Dependencies
    /// - crates/geom/src/lib.rs
    pub fn pin_position(&self, number: &str) -> Option<Point> {
        self.pin_world_position(number, None)
    }
}
/// Why a net cannot be set private.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetPrivateBlock {
    /// The net carries a power symbol, global label or hierarchy port.
    SymbolOrPort,
    /// The net name is a standard power or ground rail name.
    PowerName,
}
/// One named electrical net. Names are unique in a project and 1 to 128 bytes.
///
/// # Rules
/// - `id` is unique among project objects and is never 0.
/// - Optional length and electrical fields are checked in `Project::validate`.
///
/// # Dependencies
/// - crates/doc/src/net_properties.rs
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Net {
    /// Stable object id, never 0.
    pub id: Id,
    /// Unique net name, 1 to 128 bytes.
    pub name: String,
    /// True when the net is local to its page and never joins a same-named net on another page.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub private: bool,
    /// The sheet instance whose copy of the schematic created this net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instance: Option<Id>,
    /// Target total routed length for this net, in millimetres. Only checked
    /// when the net belongs to no net class; classified nets follow their
    /// class target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_length: Option<f64>,
    /// How far this net may deviate from its target length, in millimetres.
    /// Defaults to zero, and requires a target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_tolerance: Option<f64>,
    /// Largest total routed length allowed for this net, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<f64>,
    /// Target characteristic impedance in ohms; overrides the net class when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_target: Option<f64>,
    /// Allowed deviation from the impedance target, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_tolerance_pct: Option<f64>,
    /// Transmission line structure for width advice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_structure: Option<String>,
    /// Copper layer record names that bound the trace; when absent the class list applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_layers: Option<Vec<String>>,
    /// Maximum continuous current in ampere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// Allowed temperature rise in kelvin for the current rating.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_rise: Option<f64>,
    /// Working voltage in volt RMS for clearance rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_voltage: Option<f64>,
    /// Insulation coordination class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation: Option<String>,
    /// How the return path must behave under this net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_path_rule: Option<String>,
}
/// A check the designer wrote themselves: one plain measurement with one
/// limit, re-run with the built-in checks after every edit. The measure is
/// one of a fixed list (a wire thinner than, a wire longer than, more parts,
/// more vias, or more wires on one net than the limit), so a check stays
/// readable without any query language.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomCheck {
    /// Stable object id, never 0.
    pub id: Id,
    /// Plain words for what this check means, shown wherever it reports.
    pub name: String,
    /// One of: "track width below", "track length above", "part count above",
    /// "via count above", "net track count above".
    pub measure: String,
    /// The number the measure is compared against: millimetres for wire
    /// measures, a plain count otherwise.
    pub limit: f64,
    /// "error" or "warning", how loudly a breach is reported.
    pub severity: String,
}
/// A named group of nets sharing one clearance requirement and one default
/// track width. A net belongs to at most one class; nets in no class follow
/// the board default.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NetClass {
    /// Stable object id, never 0.
    pub id: Id,
    /// Unique class name, 1 to 128 bytes.
    pub name: String,
    /// Minimum copper clearance between members of this class and other
    /// copper, in millimetres.
    pub clearance: f64,
    /// Default track width for members of this class, in millimetres.
    pub width: f64,
    /// Smallest track width this class allows, in millimetres. Set to turn
    /// narrower member tracks into a design rule finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f64>,
    /// Largest track width this class allows, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f64>,
    /// Target total routed length for member nets, in millimetres. Nets in
    /// this class whose copper totals fall outside target ± tolerance are
    /// reported as length findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_length: Option<f64>,
    /// How far a member net may deviate from the target length, in
    /// millimetres. Defaults to zero, an exact match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_tolerance: Option<f64>,
    /// Largest total routed length allowed for member nets, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_length: Option<f64>,
    /// Longest dead-end copper branch allowed on member nets, in millimetres.
    /// Absent means no stub check; zero means no stubs at all.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stub: Option<f64>,
    /// Maximum plated vias allowed on each member net. Absent means no limit;
    /// zero means no vias.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_vias: Option<u32>,
    /// Default outer via pad diameter for member nets, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_diameter: Option<f64>,
    /// Default drilled hole for member vias, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via_drill: Option<f64>,
    /// Back-drill applied to member vias that carry none of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrill: Option<BackDrill>,
    /// Default track width for differential pairs on member nets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_width: Option<f64>,
    /// Default coupling gap for differential pairs on member nets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pair_gap: Option<f64>,
    /// Target single-ended impedance in ohms for member nets; stored for
    /// profiles and future checks, not enforced by differential-pair rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_impedance: Option<f64>,
    /// Nets belonging to this class.
    #[serde(default)]
    pub nets: Vec<Id>,
    /// Built-in or custom rule profile that last applied these values, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Default target characteristic impedance in ohms for member nets.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_target: Option<f64>,
    /// Default impedance tolerance in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_tolerance_pct: Option<f64>,
    /// Default transmission line structure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_structure: Option<String>,
    /// Default copper layer record names that bound member traces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_layers: Vec<String>,
    /// Default maximum continuous current in ampere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// Default allowed temperature rise in kelvin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub temperature_rise: Option<f64>,
    /// Default working voltage in volt RMS.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_voltage: Option<f64>,
    /// Default insulation coordination class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation: Option<String>,
    /// Default return path rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub return_path_rule: Option<String>,
    /// When true, return-path checks apply to member nets (fast signals).
    #[serde(default)]
    pub fast: bool,
    /// Rise time of signals on member nets, stored in seconds. Project settings
    /// edit it in nanoseconds. Drives parallel-run crosstalk estimates and the
    /// electrically-long track check when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise_time: Option<f64>,
    /// Smallest arc radius allowed on member tracks, in millimetres. Set to
    /// turn tighter curved segments into a design rule finding.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_radius: Option<f64>,
    /// Default corner rounding radius for member tracks, in millimetres. When
    /// set, rounding commands use this before the three-times-width default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<f64>,
}
/// A clearance requirement between two named nets, stricter than either
/// class or the board default when it is larger.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NetPairRule {
    /// Ids of the two nets the rule sits between.
    pub a: Id,
    /// Id of the second net. Must differ from `a` and must not be 0.
    pub b: Id,
    /// Minimum copper separation between the two nets, in millimetres.
    pub clearance: f64,
    /// Rule profile that last applied this pair clearance, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}
impl NetPairRule {
    fn valid(&self) -> bool {
        self.a != self.b
            && self.a != 0
            && self.b != 0
            && self.clearance.is_finite()
            && self.clearance > 0.0
            && self.clearance <= 100.0
    }
}
/// A differential pair: two named nets that carry one signal, routed side by
/// side with a fixed coupling gap and, optionally, matched total lengths.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DiffPair {
    /// Stable object id, never 0.
    pub id: Id,
    /// Pair name, for example "USB_D".
    pub name: String,
    /// The positive-side net.
    pub net_p: Id,
    /// The negative-side net; must differ from the positive side.
    pub net_n: Id,
    /// Distance the two sides should keep from each other, in millimetres.
    /// Copper closer than this reports a coupling finding.
    pub gap: f64,
    /// How far the two routed lengths may differ, in millimetres; absent
    /// means length matching is not checked for this pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_tolerance: Option<f64>,
    /// When true, both sides must carry the same number of plated vias.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub equal_vias: bool,
    /// Rule profile that last applied this differential pair, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Target differential impedance in ohms; absent means no impedance check.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_impedance: Option<f64>,
    /// Allowed fractional deviation from the target, for example 0.1 for ten
    /// percent; defaults to zero when a target is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub impedance_tolerance: Option<f64>,
    /// Largest allowed length skew between the two sides, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_limit_mm: Option<f64>,
    /// Largest allowed propagation-time skew between the two sides, in
    /// picoseconds, from each segment's layer permittivity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skew_limit_ps: Option<f64>,
    /// Longest uncoupled run allowed along either side, in millimetres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_uncoupled_length: Option<f64>,
}
impl DiffPair {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && self.net_p != self.net_n
            && self.net_p != 0
            && self.net_n != 0
            && self.gap.is_finite()
            && (0.02..=10.0).contains(&self.gap)
            && self
                .length_tolerance
                .is_none_or(|t| t.is_finite() && (0.0..=100.0).contains(&t))
            && self.target_impedance.is_none_or(|z| {
                z.is_finite()
                    && (1.0..=2000.0).contains(&z)
                    && self
                        .impedance_tolerance
                        .is_none_or(|t| t.is_finite() && (0.0..=1.0).contains(&t))
            })
            && self.impedance_tolerance.is_none_or(|t| {
                self.target_impedance.is_some() && t.is_finite() && (0.0..=1.0).contains(&t)
            })
            && self
                .skew_limit_mm
                .is_none_or(|t| t.is_finite() && (0.0..=100.0).contains(&t))
            && self
                .skew_limit_ps
                .is_none_or(|t| t.is_finite() && (0.0..=10_000_000.0).contains(&t))
            && self
                .max_uncoupled_length
                .is_none_or(|t| t.is_finite() && (0.0..=1000.0).contains(&t))
    }
}
/// Which kinds of copper a keepout keeps out. Every kind is forbidden unless
/// its flag is turned off, so a plain keepout excludes all copper.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Keepout {
    /// Tracks may not enter the area.
    #[serde(default = "forbidden")]
    pub tracks: bool,
    /// Vias may not enter the area.
    #[serde(default = "forbidden")]
    pub vias: bool,
    /// Pads may not enter the area.
    #[serde(default = "forbidden")]
    pub pads: bool,
    /// Poured zones and other copper regions may not enter the area.
    #[serde(default = "forbidden")]
    pub zones: bool,
}
fn forbidden() -> bool {
    true
}

/// Preset keepout kinds for profiles and engine commands.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RuleForbid {
    AllCopper,
    Tracks,
    Vias,
    Pads,
    Zones,
}

impl RuleForbid {
    pub fn parse(name: &str) -> Result<Self, String> {
        match name {
            "all_copper" => Ok(Self::AllCopper),
            "tracks" => Ok(Self::Tracks),
            "vias" => Ok(Self::Vias),
            "pads" => Ok(Self::Pads),
            "zones" => Ok(Self::Zones),
            other => Err(format!("unknown forbid kind {other}")),
        }
    }

    pub fn into_keepout(self) -> Keepout {
        match self {
            Self::AllCopper => Keepout {
                tracks: true,
                vias: true,
                pads: true,
                zones: true,
            },
            Self::Tracks => Keepout {
                tracks: true,
                vias: false,
                pads: false,
                zones: false,
            },
            Self::Vias => Keepout {
                tracks: false,
                vias: true,
                pads: false,
                zones: false,
            },
            Self::Pads => Keepout {
                tracks: false,
                vias: false,
                pads: true,
                zones: false,
            },
            Self::Zones => Keepout {
                tracks: false,
                vias: false,
                pads: false,
                zones: true,
            },
        }
    }
}

impl Default for Keepout {
    fn default() -> Self {
        Self {
            tracks: true,
            vias: true,
            pads: true,
            zones: true,
        }
    }
}
/// A length-match group: several nets whose routed lengths must stay within
/// one tolerance of each other, such as the data lines of a parallel bus.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LengthGroup {
    /// Stable object id, never 0.
    pub id: Id,
    /// Group name, for example "DDR_DATA0".
    pub name: String,
    /// Two to 32 distinct nets.
    pub nets: Vec<Id>,
    /// Largest allowed difference between the longest and shortest routed
    /// net, in millimetres.
    pub tolerance: f64,
    /// When set, every other net is measured against this member instead of
    /// against the group's shortest and longest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Id>,
    /// When true, each net's routed length counts on one copper layer only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_layer: bool,
    /// Rule profile that last applied this group, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}
impl LengthGroup {
    fn valid(&self) -> bool {
        let distinct: BTreeSet<&Id> = self.nets.iter().collect();
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && (2..=32).contains(&self.nets.len())
            && distinct.len() == self.nets.len()
            && !self.nets.contains(&0)
            && self.tolerance.is_finite()
            && (0.0..=100.0).contains(&self.tolerance)
            && self
                .reference
                .is_none_or(|r| r != 0 && self.nets.contains(&r))
            && self
                .profile
                .as_ref()
                .is_none_or(|p| !p.is_empty() && p.len() <= 64)
    }
}
/// A rectangular board area that demands a stricter minimum copper
/// separation: copper lying wholly inside the rectangle, on the matching
/// layer and net when those filters are set, must clear by at least the
/// area's gap. The area raises the required clearance; it never lowers the
/// net-pair requirement.
///
/// With [`RuleArea::keepout`] set the area instead forbids copper: nothing of
/// a kind the keepout names may come within `clearance` of the rectangle. The
/// layer filter narrows a keepout to one copper side, and the net filter lets
/// that one net through, which is how a ground pour is allowed under a part
/// while every trace stays out.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RuleArea {
    /// Stable object id, never 0.
    pub id: Id,
    /// Optional note describing the area, such as a sensor or high-voltage
    /// zone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// When set, the area only constrains copper of this net on one side of
    /// each pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<Id>,
    /// When set, the area only constrains copper on this copper layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<Layer>,
    /// Minimum copper separation demanded inside the area, in millimetres.
    pub clearance: f64,
    /// When set, the area is a keepout: copper of the kinds it names may not
    /// come within `clearance` of the rectangle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keepout: Option<Keepout>,
    /// When set, components inside the area may not stand taller than this,
    /// in millimetres: a height restriction for boards that must fit under a
    /// cover or past another board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<f64>,
    /// The rectangle itself.
    pub region: RuleRegion,
    /// Rule profile that last applied this area, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Preset keepout kind; when set it overrides [`Self::keepout`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forbid: Option<RuleForbid>,
    /// When set, `region` is footprint-local millimetres and moves with the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub footprint_ref: Option<String>,
}
fn profile_tag_valid(tag: &Option<String>) -> bool {
    tag.as_ref().is_none_or(|s| !s.is_empty() && s.len() <= 64)
}
impl RuleArea {
    /// Keepout flags in effect, from [`Self::forbid`] or [`Self::keepout`].
    pub fn active_keepout(&self) -> Option<Keepout> {
        if let Some(forbid) = self.forbid {
            return Some(forbid.into_keepout());
        }
        self.keepout
    }

    /// True when this area keeps copper out on `layer` for `net`. A keepout
    /// with a net filter lets that one net through; a keepout with a layer
    /// filter only bites on that side of the board.
    pub fn keepout_applies(&self, layer: Layer, net: Id) -> bool {
        self.active_keepout().is_some()
            && self.net.is_none_or(|n| n != net)
            && self.layer.is_none_or(|l| l == layer)
    }
    /// The rectangle grown outward by the keepout clearance, which is the
    /// copper-free margin a keepout demands.
    pub fn keepout_rect(&self) -> RuleRegion {
        let margin = self.clearance.max(0.0);
        RuleRegion {
            x: self.region.x - margin,
            y: self.region.y - margin,
            width: self.region.width + margin * 2.0,
            height: self.region.height + margin * 2.0,
        }
    }
    fn valid(&self) -> bool {
        self.id != 0
            && self.clearance.is_finite()
            && self.clearance > 0.0
            && self.clearance <= 100.0
            && self
                .name
                .as_ref()
                .is_none_or(|n| !n.is_empty() && n.len() <= 64)
            && self.region.width.is_finite()
            && self.region.height.is_finite()
            && self.region.width > 0.0
            && self.region.height > 0.0
            && self.region.width <= 1000.0
            && self.region.height <= 1000.0
            && self.region.x >= -1000.0
            && self.region.y >= -1000.0
            && self.region.x + self.region.width <= 1000.0
            && self.region.y + self.region.height <= 1000.0
            && self.max_height.is_none_or(|h| (0.1..=100.0).contains(&h))
            && self
                .footprint_ref
                .as_ref()
                .is_none_or(|r| !r.is_empty() && r.len() <= 64)
    }
}
/// One pin on one placed component, used as a wire end or a no-connect target.
///
/// # Rules
/// - `component` must name a component in the project.
/// - `pin` is the pin number string on that component.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PinRef {
    /// Component that owns the pin.
    pub component: Id,
    /// Pin number on that component.
    pub pin: String,
    /// Schematic unit copy when the same physical pin repeats on several units.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<u32>,
}
/// A logical schematic connection between two pins on one net.
///
/// # Rules
/// - `net` must exist, and both pins must already carry that net.
/// - Connectivity is stored here. It is not inferred from drawing.
///
/// # Dependencies
/// - crates/doc/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Wire {
    /// Stable object id, never 0.
    pub id: Id,
    /// Net this wire belongs to.
    pub net: Id,
    /// Pin at the start of the connection.
    pub from: PinRef,
    /// Pin at the end of the connection.
    pub to: PinRef,
}
/// A named annotation attached to a logical net: a local, global,
/// hierarchical or power symbol. A label names one net by id. Placing a label
/// with a typed name finds the net of that name or creates it, so two labels of
/// one name always end up on one net.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Label {
    /// Stable object id, never 0.
    pub id: Id,
    /// `label`, `global`, `hierarchical`, `power` or `junction`.
    pub kind: String,
    /// Logical net the label names.
    pub net: Id,
    /// Anchor position in millimetres. A junction stores its point on a wire.
    pub position: Point,
    /// Text rotation in degrees, ignored for junctions.
    pub rotation: f64,
    /// Bus notation carried by a bus label, like DB*8; empty for every other
    /// kind. A bus label names a group of nets, so it carries no single net.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// Symbol drawn for a power symbol: one of [`Label::POWER_STYLES`]. Empty
    /// means the default (`bar`, or `ground` on a net named like ground).
    /// Every other kind leaves it empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub style: String,
}
impl Label {
    /// The symbols a power symbol can take: ground, bar, arrow and negative.
    pub const POWER_STYLES: [&'static str; 4] = ["ground", "bar", "arrow", "negative"];
    /// Allowed `Label::kind` values: label, global, hierarchical, power, junction, bus.
    pub const KINDS: [&'static str; 6] = [
        "label",
        "global",
        "hierarchical",
        "power",
        "junction",
        "bus",
    ];
}
/// A flag marking a pin intentionally unconnected, that
/// suppresses its unconnected-pin violation.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NoConnectFlag {
    /// Stable object id, never 0.
    pub id: Id,
    /// Pin that is intentionally left unconnected.
    pub pin: PinRef,
}
/// A named hierarchy port placed on a schematic page, declaring that a net
/// enters or leaves that page here. Ports sharing a name on different pages
/// carry the same net; the engine enforces that when placing them.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Port {
    /// Stable object id, never 0.
    pub id: Id,
    /// Port name, unique on its page, 1 to 63 bytes.
    pub name: String,
    /// Net the port carries.
    pub net: Id,
    /// The page the port sits on; 0 is the root page.
    pub sheet: Id,
    /// Port position in millimetres.
    pub position: Point,
    /// Signal direction at this port: input, output, bidirectional or passive.
    #[serde(default = "default_port_direction")]
    pub direction: String,
    /// Interchange file uuid for hierarchy round-trip, when present in the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interchange_uuid: Option<String>,
}

fn default_port_direction() -> String {
    "bidirectional".to_owned()
}
/// Free-form schematic wire drawn by the user with explicit vertices.
/// Connectivity stays explicit: `net` is assigned by a command, never inferred from crossings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DrawnWire {
    /// Stable object id, never 0.
    pub id: Id,
    /// Logical net carried by this wire, or none until it is assigned.
    pub net: Option<Id>,
    /// Vertices in draw order, in millimetres.
    pub points: Vec<Point>,
}
/// A free-standing drawing primitive for schematic annotations and board
/// graphics. Shapes are explicit; nothing is inferred from geometry.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Graphic {
    /// Stable object id, never 0.
    pub id: Id,
    /// `schematic` or `board`.
    pub layer: String,
    /// `line`, `rect`, `circle`, `arc`, `polygon` or `text`.
    pub shape: String,
    /// Vertices in draw order, in millimetres. A circle stores its centre first,
    /// an arc stores start, middle and end, and text stores its anchor.
    pub points: Vec<Point>,
    /// Stroke width in millimetres, circle and arc radius, or text size.
    pub width: f64,
    /// Text content for the text shape, empty for every other shape.
    pub text: String,
    /// Text rotation in degrees about the anchor for the text shape only. It
    /// turns from +x toward +y, as `Point::rotate` does: anticlockwise on the
    /// board view, clockwise on a schematic sheet, where y runs down.
    #[serde(default)]
    pub rotation: f64,
    /// Fabrication sublayer for a board graphic: `F.SilkS`, `B.SilkS`,
    /// `F.Mask` or `B.Mask`. Empty keeps the legacy behaviour (front
    /// artwork only, no mask meaning).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub sublayer: String,
    /// Stroke colour as `#rrggbb`; empty draws in the theme's default ink.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub color: String,
}
/// Fabrication sublayer names a board graphic may carry.
pub const GRAPHIC_SUBLAYERS: [&str; 4] = ["F.SilkS", "B.SilkS", "F.Mask", "B.Mask"];
impl Graphic {
    /// Required vertex count for each shape, or none for an unknown shape.
    pub fn vertex_rule(shape: &str) -> Option<(usize, usize)> {
        match shape {
            "line" | "rect" => Some((2, 2)),
            "arc" => Some((3, 3)),
            "circle" | "text" => Some((1, 1)),
            "polygon" => Some((3, 256)),
            _ => None,
        }
    }
    /// Polyline used to render the shape, or none for text.
    pub fn outline(&self) -> Option<Vec<Point>> {
        let (min, _) = Self::vertex_rule(self.shape.as_str())?;
        if self.points.len() < min {
            return None;
        }
        let first = self.points.first().copied()?;
        match self.shape.as_str() {
            "line" => Some(self.points.clone()),
            "rect" => {
                let opposite = self.points.get(1).copied()?;
                Some(vec![
                    first,
                    Point::new(opposite.x, first.y),
                    opposite,
                    Point::new(first.x, opposite.y),
                    first,
                ])
            }
            "polygon" => {
                let mut points = self.points.clone();
                points.push(first);
                Some(points)
            }
            "circle" => {
                let start = Point::new(first.x + self.width, first.y);
                Some(self.arc_points(first, start, start, self.width, 0.0, 360.0))
            }
            "arc" => {
                let middle = self.points.get(1).copied()?;
                let last = self.points.get(2).copied()?;
                let (centre, radius) = circle_through(first, middle, last)?;
                let angle = |p: Point| (p.y - centre.y).atan2(p.x - centre.x).to_degrees();
                let (start, mid, end) = (angle(first), angle(middle), angle(last));
                // The middle point decides which way the arc sweeps.
                let counter_clockwise = on_arc(start, end, mid);
                let sweep = if counter_clockwise {
                    wrap_360(end - start)
                } else {
                    wrap_360(end - start) - 360.0
                };
                Some(self.arc_points(centre, first, last, radius, start, sweep))
            }
            _ => None,
        }
    }
    /// Samples a circular path without any trigonometric discontinuity at the ends:
    /// the first and last samples are the exact supplied endpoints.
    fn arc_points(
        &self,
        centre: Point,
        start: Point,
        end: Point,
        radius: f64,
        start_degrees: f64,
        sweep_degrees: f64,
    ) -> Vec<Point> {
        if !radius.is_finite() || radius <= 0.0 || !sweep_degrees.is_finite() {
            return vec![start];
        }
        let steps = (sweep_degrees.abs() / 15.0).ceil() as usize;
        let steps = steps.clamp(1, 256);
        let mut points = Vec::with_capacity(steps + 1);
        points.push(start);
        for step in 1..steps {
            let angle = start_degrees + sweep_degrees * step as f64 / steps as f64;
            let (sin, cos) = angle.to_radians().sin_cos();
            points.push(Point::new(centre.x + radius * cos, centre.y + radius * sin));
        }
        points.push(end);
        points
    }

    /// Short plain label for a tree row or picker, enough to tell shapes apart.
    pub fn tree_label(&self) -> String {
        if self.shape == "text" {
            let word = if self.text.is_empty() {
                "empty".into()
            } else {
                self.text.clone()
            };
            return format!("Text “{word}”");
        }
        match self.shape.as_str() {
            "line" if self.points.len() >= 2 => {
                let a = &self.points[0];
                let b = &self.points[1];
                format!("Line {} to {}", Self::tree_point(a), Self::tree_point(b))
            }
            "rect" if self.points.len() >= 2 => {
                let a = &self.points[0];
                let b = &self.points[1];
                let (width, height) = ((b.x - a.x).abs(), (b.y - a.y).abs());
                format!(
                    "Box at {} · {:.2} × {:.2} mm",
                    Self::tree_point(a),
                    width,
                    height
                )
            }
            "circle" if !self.points.is_empty() => {
                let c = &self.points[0];
                format!(
                    "Circle at {} · {:.2} mm across",
                    Self::tree_point(c),
                    self.width * 2.0
                )
            }
            "arc" if self.points.len() >= 3 => {
                format!(
                    "Arc {} to {}",
                    Self::tree_point(&self.points[0]),
                    Self::tree_point(&self.points[2])
                )
            }
            "polygon" if self.points.len() >= 3 => {
                let (mut min_x, mut max_x, mut min_y, mut max_y) = (
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                    f64::INFINITY,
                    f64::NEG_INFINITY,
                );
                for p in &self.points {
                    min_x = min_x.min(p.x);
                    max_x = max_x.max(p.x);
                    min_y = min_y.min(p.y);
                    max_y = max_y.max(p.y);
                }
                let anchor = &self.points[0];
                format!(
                    "Outline at {} · {:.2} × {:.2} mm",
                    Self::tree_point(anchor),
                    max_x - min_x,
                    max_y - min_y
                )
            }
            "polygon" => format!("Outline through {} points", self.points.len()),
            other => other.to_owned(),
        }
    }

    fn tree_point(p: &Point) -> String {
        format!("{}, {}", p.x.round(), p.y.round())
    }
}
/// Centre and radius of the unique circle through three points, or none when the
/// points are collinear.
pub fn circle_through(a: Point, b: Point, c: Point) -> Option<(Point, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if !d.is_finite() || d.abs() < 1e-9 {
        return None;
    }
    let (a2, b2, c2) = (
        a.x * a.x + a.y * a.y,
        b.x * b.x + b.y * b.y,
        c.x * c.x + c.y * c.y,
    );
    let centre = Point::new(
        (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d,
        (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d,
    );
    if !centre.valid() {
        return None;
    }
    let radius = centre.distance(a);
    if !positive(radius) {
        return None;
    }
    Some((centre, radius))
}
/// Wraps degrees into 0..360 so a sweep length can be computed.
fn wrap_360(degrees: f64) -> f64 {
    let value = degrees % 360.0;
    if value < 0.0 { value + 360.0 } else { value }
}
/// Whether an angle lies on the counter-clockwise arc from start to end.
fn on_arc(start: f64, end: f64, test: f64) -> bool {
    wrap_360(test - start) <= wrap_360(end - start)
}
/// A pad's drilled hole as a capsule: end centres, radius and plating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PadDrill {
    /// One end centre of the hole, in footprint coordinates.
    pub start: Point,
    /// The other end centre; the same point for a round hole.
    pub end: Point,
    /// Hole radius in millimetres.
    pub radius: f64,
    /// True when the hole wall is plated.
    pub plated: bool,
}
/// One copper or mechanical pad on a placed footprint.
///
/// # Rules
/// - Plated pads need a number (several pads of one pin repeat it), a valid offset and a positive diameter.
/// - Unplated pads may have an empty number and a zero diameter, and carry no net.
/// - When `geometry` is set, its number and position must match this pad.
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Pad {
    /// Pad number: the pin it belongs to. Several pads may share one number.
    pub number: String,
    /// Pad centre in footprint-local millimetres.
    pub offset: Point,
    /// Smaller copper size in millimetres, or the circle diameter.
    pub diameter: f64,
    /// Net this pad carries, when it is connected.
    pub net: Option<Id>,
    /// True when this pad is castellated: plated and cut at a board edge so
    /// another board can be soldered onto it. Absent means not castellated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub castellated: Option<bool>,
    /// Imported pad shape, size, drill and layers, when the footprint has them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geometry: Option<pcbcraft_library::FootprintPad>,
}
impl Default for Pad {
    /// A 1 mm pad numbered 1 on no net.
    fn default() -> Self {
        Self {
            number: "1".into(),
            offset: Point::default(),
            diameter: 1.0,
            net: None,
            castellated: None,
            geometry: None,
        }
    }
}
impl Pad {
    /// Closed outline of the drilled hole in footprint coordinates.
    ///
    /// # Rules
    /// - Empty when the pad has no geometry or no drill entry.
    /// - Reuses the pad outline logic with the drill size and offset applied.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs
    pub fn drill_outline_points(&self) -> Vec<Point> {
        let Some(g) = &self.geometry else {
            return vec![];
        };
        let Some(drill) = &g.drill else { return vec![] };
        let mut hole = g.clone();
        hole.size = drill.size;
        hole.shape = "oval".into();
        hole.roundrect_ratio = None;
        hole.chamfer = None;
        hole.polygon.clear();
        hole.position = self.offset.offset(drill.offset.rotate(-g.rotation));
        Pad {
            number: String::new(),
            offset: hole.position,
            diameter: drill.size.x.min(drill.size.y),
            net: None,
            castellated: None,
            geometry: Some(hole),
        }
        .outline_points()
    }
    /// Maximum chord approximation error of the rounded copper outline.
    pub fn outline_error(&self) -> f64 {
        self.geometry
            .as_ref()
            .map(|p| {
                let radius = match p.shape.as_str() {
                    "oval" => p.size.x.min(p.size.y) / 2.0,
                    "roundrect" => p.size.x.min(p.size.y) * p.roundrect_ratio.unwrap_or(0.0),
                    _ => 0.0,
                };
                radius * (1.0 - (std::f64::consts::PI / 64.0).cos())
            })
            .unwrap_or(0.0)
    }
    /// Closed copper outline in footprint-local coordinates. Every shape except
    /// `custom` is convex; custom outlines are simple polygons.
    pub fn outline_points(&self) -> Vec<Point> {
        let Some(g) = &self.geometry else {
            return self.finish_outline(rounded_rect(
                Point::new(self.diameter, self.diameter),
                self.diameter / 2.0,
            ));
        };
        let points = match g.shape_kind() {
            PadShape::Circle | PadShape::Oval => rounded_rect(g.size, g.size.x.min(g.size.y) / 2.0),
            PadShape::RoundRect { ratio } => rounded_rect(g.size, g.size.x.min(g.size.y) * ratio),
            PadShape::Rect | PadShape::Unsupported => rounded_rect(g.size, 0.0),
            PadShape::Chamfered(chamfer) => chamfered_rect(g.size, chamfer),
            PadShape::Custom { polygon } => polygon.to_vec(),
        };
        let mut points = self.finish_outline(points);
        for p in &mut points {
            *p = self.offset.offset(p.rotate(-g.rotation));
        }
        points
    }
    /// The drilled hole of this pad as a capsule in footprint coordinates
    /// before the footprint is placed: its two end centres, its radius, and
    /// whether the wall is plated. A round hole has equal ends. `None` when the
    /// pad has no drill.
    ///
    /// # Rules
    /// The hole centre includes the drill offset, turned with the pad, the same
    /// way the copper snapshot in `crates/rules/src/lib.rs` places it.
    ///
    /// # Dependencies
    /// `pcbcraft_library::Drill` in `crates/library/src/lib.rs`.
    ///
    /// # Do not
    /// Do not apply the footprint position or rotation here; callers do.
    pub fn drill_capsule(&self) -> Option<PadDrill> {
        let g = self.geometry.as_ref()?;
        let d = g.drill.as_ref()?;
        let radius = d.size.x.min(d.size.y) / 2.0;
        let axis = Point::new(
            (d.size.x / 2.0 - radius).max(0.0),
            (d.size.y / 2.0 - radius).max(0.0),
        );
        let at = |local: Point| self.offset.offset(local.rotate(-g.rotation));
        Some(PadDrill {
            start: at(d.offset.offset(axis)),
            end: at(d.offset.offset(Point::new(-axis.x, -axis.y))),
            radius,
            plated: g.pad_type != "np_thru_hole" && g.pad_type != "unplated",
        })
    }
    /// Thinnest copper ring left around the plated hole of this pad, in
    /// millimetres, after adding `allowance` to the finished drill to get the
    /// tool size. `None` for a pad with no plated hole.
    ///
    /// # Rules
    /// The ring is measured to the nearest pad edge from the hole's true
    /// centre, so an offset or oval drill reports its thin side. A round pad
    /// uses its exact radius rather than the sampled outline.
    ///
    /// # Dependencies
    /// `Pad::drill_capsule` and `Pad::outline_points` in this file.
    ///
    /// # Do not
    /// Do not use the larger pad side; that hides a thin ring.
    pub fn min_annular_ring(&self, allowance: f64) -> Option<f64> {
        let hole = self.drill_capsule().filter(|h| h.plated)?;
        let tool_radius = hole.radius + allowance / 2.0;
        if let Some(g) = &self.geometry
            && matches!(g.shape_kind(), PadShape::Circle)
        {
            let reach = self
                .offset
                .distance(hole.start)
                .max(self.offset.distance(hole.end));
            return Some(g.size.x.min(g.size.y) / 2.0 - reach - tool_radius);
        }
        let outline = self.outline_points();
        outline
            .windows(2)
            .map(|edge| pcbcraft_geom::segment_distance(hole.start, hole.end, edge[0], edge[1]))
            .reduce(f64::min)
            .map(|d| d - tool_radius)
    }
    fn finish_outline(&self, mut points: Vec<Point>) -> Vec<Point> {
        if let Some(first) = points.first().copied() {
            points.push(first);
        }
        if self.geometry.is_none() {
            for p in &mut points {
                *p = self.offset.offset(*p);
            }
        }
        points
    }
    /// True when the outline can be filled as one convex polygon.
    pub fn outline_is_convex(&self) -> bool {
        !self
            .geometry
            .as_ref()
            .is_some_and(|g| matches!(g.shape_kind(), PadShape::Custom { .. }))
    }
    /// Radius of a disc about the pad origin that is certainly copper; used for
    /// conservative connectivity.
    pub fn contact_radius(&self) -> f64 {
        let Some(g) = &self.geometry else {
            return self.diameter / 2.0;
        };
        match g.shape_kind() {
            PadShape::Chamfered(chamfer) => {
                let (hx, hy) = (g.size.x / 2.0, g.size.y / 2.0);
                let cut = g.size.x.min(g.size.y) * chamfer.ratio;
                hx.min(hy)
                    .min((hx + hy - cut) / std::f64::consts::SQRT_2)
                    .max(0.0)
            }
            _ => self.diameter / 2.0,
        }
    }
    /// Radius of a disc about the pad origin that reaches all copper, in millimetres.
    ///
    /// # Rules
    /// - Custom polygons use the farthest vertex; pads without geometry use `diameter / 2`.
    pub fn bounding_radius(&self) -> f64 {
        self.geometry
            .as_ref()
            .map(|p| match p.shape_kind() {
                PadShape::Circle => p.size.x / 2.0,
                PadShape::Custom { polygon } => polygon
                    .iter()
                    .map(|v| v.x.hypot(v.y))
                    .fold(p.size.x.hypot(p.size.y) / 2.0, f64::max),
                _ => p.size.x.hypot(p.size.y) / 2.0,
            })
            .unwrap_or(self.diameter / 2.0)
    }
}
/// Open vertex ring of a rectangle with circular corners of the given radius.
fn rounded_rect(size: Point, radius: f64) -> Vec<Point> {
    let hx = size.x / 2.0;
    let hy = size.y / 2.0;
    if radius <= 1e-9 {
        return vec![
            Point::new(-hx, -hy),
            Point::new(hx, -hy),
            Point::new(hx, hy),
            Point::new(-hx, hy),
        ];
    }
    let mut points = Vec::with_capacity(68);
    for (x, y, start) in [
        (hx - radius, hy - radius, 0.0),
        (-hx + radius, hy - radius, 90.0),
        (-hx + radius, -hy + radius, 180.0),
        (hx - radius, -hy + radius, 270.0),
    ] {
        for i in 0..=16 {
            let angle = (start + i as f64 * 90.0 / 16.0_f64).to_radians();
            points.push(Point::new(
                x + radius * angle.cos(),
                y + radius * angle.sin(),
            ));
        }
    }
    points
}
/// Open vertex ring of a rectangle with straight cuts at the selected corners.
/// Corner names are pad-local with y pointing down.
pub fn chamfered_rect(size: Point, chamfer: pcbcraft_library::PadChamfer) -> Vec<Point> {
    let hx = size.x / 2.0;
    let hy = size.y / 2.0;
    let cut = size.x.min(size.y) * chamfer.ratio;
    let c = chamfer.corners;
    let mut points = Vec::with_capacity(8);
    let mut corner = |cut_it: bool, square: Point, before: Point, after: Point| {
        if cut_it {
            points.extend([before, after]);
        } else {
            points.push(square);
        }
    };
    corner(
        c.bottom_right,
        Point::new(hx, hy),
        Point::new(hx, hy - cut),
        Point::new(hx - cut, hy),
    );
    corner(
        c.bottom_left,
        Point::new(-hx, hy),
        Point::new(-hx + cut, hy),
        Point::new(-hx, hy - cut),
    );
    corner(
        c.top_left,
        Point::new(-hx, -hy),
        Point::new(-hx, -hy + cut),
        Point::new(-hx + cut, -hy),
    );
    corner(
        c.top_right,
        Point::new(hx, -hy),
        Point::new(hx - cut, -hy),
        Point::new(hx, -hy + cut),
    );
    // A 0.5 ratio on a square side makes neighbouring cuts meet; drop the
    // repeated meeting vertices so the ring stays simple.
    points.dedup_by(|a, b| a.distance(*b) < 1e-12);
    if points.len() > 1
        && points
            .first()
            .zip(points.last())
            .is_some_and(|(a, b)| a.distance(*b) < 1e-12)
    {
        points.pop();
    }
    points
}
/// One placed part on the board: parent component, pose and local pads.
///
/// # Rules
/// - Copper side comes from `side`; individual pads do not store their own board side.
/// - Drill detail is in these fields (`pads[].geometry.drill`).
/// - Only graphics come from the library link.
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Footprint {
    /// Stable id within the project.
    pub id: Id,
    /// Schematic component this footprint instantiates.
    pub component: Id,
    /// Footprint origin on the board, in millimetres.
    pub position: Point,
    /// Rotation in degrees about the footprint origin.
    pub rotation: f64,
    /// True when this footprint is locked in place so placement commands refuse
    /// to move it. Absent means unlocked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locked: Option<bool>,
    /// Which board side the footprint is soldered on. Absent means the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    /// Board side the part is mounted on; absent means the top. Pad copper and
    /// the silk, mask and paste layers are derived from it, never stored per pad.
    pub side: Option<Layer>,
    /// Pads in footprint-local coordinates, merged from the library at placement time.
    pub pads: Vec<Pad>,
    /// Source subtrees of an imported file this model has no field for, kept
    /// as text and written back on export. Empty for natively made objects.
    #[serde(default, skip_serializing_if = "PreservedSource::is_empty")]
    pub preserved: PreservedSource,
}
/// Swap `F.` and `B.` layer name prefixes; other names are unchanged.
/// A library pad as it sits when its part is mounted on the bottom: x offset,
/// rotation and drill offset turned about the part's local vertical axis.
///
/// # Rules
/// - Layer names stay as authored; `Footprint::pad_geometry_layers` swaps them.
///
/// # Do not
/// - Write the result back to the library; packages stay authored on the top.
pub fn mirrored_pad_for_bottom(
    source: &pcbcraft_library::FootprintPad,
) -> pcbcraft_library::FootprintPad {
    let mut pad = source.clone();
    pad.position = Point::new(-pad.position.x, pad.position.y);
    pad.rotation = -pad.rotation;
    if let Some(drill) = &mut pad.drill {
        drill.offset = Point::new(-drill.offset.x, drill.offset.y);
    }
    pad
}
/// Turn a bottom-mount footprint graphic from board-file form into the
/// top-authored library form: swap `F.` and `B.` layer names and mirror
/// local x. Applying it twice restores the board form.
///
/// # Rules
/// - Packages stay authored on the top; `Footprint::board_side` picks the face.
///
/// # Do not
/// - Call this for a part mounted on the top; import and export gate on side.
pub fn top_authored_graphic_from_bottom_board(
    graphic: pcbcraft_library::Graphic,
) -> pcbcraft_library::Graphic {
    use pcbcraft_library::Graphic as G;
    let flip = |p: Point| Point::new(-p.x, p.y);
    let swap_layer = |name: String| swap_board_side_layer(&name);
    match graphic {
        G::Line {
            start,
            end,
            width,
            layer,
        } => G::Line {
            start: flip(start),
            end: flip(end),
            width,
            layer: swap_layer(layer),
        },
        G::Rectangle {
            start,
            end,
            width,
            fill,
            layer,
        } => G::Rectangle {
            start: flip(start),
            end: flip(end),
            width,
            fill,
            layer: swap_layer(layer),
        },
        G::Circle {
            center,
            radius,
            width,
            fill,
            layer,
        } => G::Circle {
            center: flip(center),
            radius,
            width,
            fill,
            layer: swap_layer(layer),
        },
        G::Arc {
            start,
            mid,
            end,
            width,
            layer,
        } => G::Arc {
            start: flip(start),
            mid: flip(mid),
            end: flip(end),
            width,
            layer: swap_layer(layer),
        },
        G::Polyline {
            points,
            width,
            fill,
            layer,
        } => G::Polyline {
            points: points.iter().map(|p| flip(*p)).collect(),
            width,
            fill,
            layer: swap_layer(layer),
        },
        G::Text {
            position,
            angle,
            text,
            size,
            layer,
        } => G::Text {
            position: flip(position),
            angle: -angle,
            text,
            size,
            layer: swap_layer(layer),
        },
    }
}
/// Swap the `F.` and `B.` prefix of a board layer name; other names such as
/// `*.Cu` pass through unchanged.
pub fn swap_board_side_layer(name: &str) -> String {
    if let Some(rest) = name.strip_prefix("F.") {
        return format!("B.{rest}");
    }
    if let Some(rest) = name.strip_prefix("B.") {
        return format!("F.{rest}");
    }
    name.to_string()
}
impl Footprint {
    /// The copper side the part is mounted on: the top unless `side` is set.
    pub fn board_side(&self) -> Layer {
        self.side.unwrap_or(Layer::Front)
    }
    /// Copper layer for a surface-mount pad; through-hole pads are handled on
    /// both layers by callers that iterate copper.
    ///
    /// # Rules
    /// - Derived from `board_side`; pads carry no side of their own.
    pub fn pad_layer(&self, _pad: &Pad) -> Layer {
        self.board_side()
    }
    /// Whether the pad has copper on `layer`: through-hole pads on both outer
    /// layers, surface pads only on the part's own side.
    pub fn pad_on_copper(&self, pad: &Pad, layer: Layer) -> bool {
        match pad.geometry.as_ref() {
            None => layer == Layer::Front,
            Some(g) if g.pad_type == "thru_hole" || g.layers.iter().any(|l| l == "*.Cu") => true,
            Some(_) => self.board_side() == layer,
        }
    }
    /// The pad's geometry layer names as placed: as authored on the top, with
    /// the `F.` and `B.` prefixes swapped on the bottom.
    pub fn pad_geometry_layers(&self, pad: &Pad) -> Vec<String> {
        let Some(g) = pad.geometry.as_ref() else {
            return vec!["F.Cu".into(), "F.Mask".into()];
        };
        if self.board_side() == Layer::Front {
            return g.layers.clone();
        }
        g.layers.iter().map(|l| swap_board_side_layer(l)).collect()
    }
    /// Points that span the placed footprint for extents and previews.
    ///
    /// # Rules
    /// - Pad copper outlines plus library graphics; a placeholder rectangle when the library link is missing.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs
    pub fn drawing_points(&self, project: &Project) -> Vec<Point> {
        let mut points: Vec<Point> = self.pads.iter().flat_map(|p| p.outline_points()).collect();
        if let Some(library) = project
            .component(self.component)
            .and_then(|c| c.library_footprint.as_ref())
        {
            for graphic in &library.definition.graphics {
                points.extend(graphic.path_points());
            }
        } else {
            points.extend([Point::new(-3.75, -1.5), Point::new(3.75, 1.5)]);
        }
        points
    }
    /// Every pad of one pin. A footprint may repeat a number (a split ground
    /// pad, a connector shield); those pads are one pin and share its net.
    pub fn pads_numbered<'a>(&'a self, number: &'a str) -> impl Iterator<Item = &'a Pad> {
        self.pads.iter().filter(move |p| p.number == number)
    }
    /// The pad of this number whose centre is nearest to the board point `at`.
    pub fn pad_nearest(&self, number: &str, at: Point) -> Option<&Pad> {
        self.pads
            .iter()
            .filter(|p| p.number == number)
            .min_by(|a, b| {
                let gap = |p: &Pad| self.pad_world_position(p).distance(at);
                gap(a).total_cmp(&gap(b))
            })
    }
    /// How many pads before `index` carry the same number. It pairs a placed
    /// pad with its library pad, since both lists keep the footprint's order.
    pub fn pad_ordinal(&self, index: usize) -> usize {
        let Some(number) = self.pads.get(index).map(|p| &p.number) else {
            return 0;
        };
        self.pads
            .iter()
            .take(index)
            .filter(|p| &p.number == number)
            .count()
    }
    /// World position of the first pad with this number, if the footprint
    /// defines it.
    ///
    /// # Do not
    /// - Use it to find the pad being drawn, exported or checked; a number may
    ///   repeat, so take [`Footprint::pad_world_position`] of that pad.
    pub fn pad_position(&self, number: &str) -> Option<Point> {
        self.pads
            .iter()
            .find(|p| p.number == number)
            .map(|p| self.pad_world_position(p))
    }
    /// World position of a placed pad, including mechanical pads with no number.
    pub fn pad_world_position(&self, pad: &Pad) -> Point {
        self.place(pad.offset)
    }
    /// Board position of a footprint-local point.
    ///
    /// # Rules
    /// - This is the one conversion from footprint space to board space; see [`place_local`].
    pub fn place(&self, local: Point) -> Point {
        place_local(self.position, self.rotation, local)
    }
    /// A footprint-local direction or offset as it points on the board.
    pub fn turn(&self, local: Point) -> Point {
        place_local(Point::default(), self.rotation, local)
    }
    /// Footprint-local point under a board position; the inverse of [`Footprint::place`].
    pub fn unplace(&self, world: Point) -> Point {
        let turned =
            Point::new(world.x - self.position.x, world.y - self.position.y).rotate(-self.rotation);
        Point::new(turned.x, -turned.y)
    }
}
/// Board position of a footprint-local point for a part at `position`.
///
/// # Rules
/// - Footprint space is y down, as library files and datasheet top views draw it.
///   The board is y up. Local y is negated first, so pin order seen from the top
///   is the same in both.
/// - Positive `rotation` turns counter clockwise seen from the top of the board.
///
/// # Do not
/// - Apply this to board-space geometry or to schematic symbols.
pub fn place_local(position: Point, rotation: f64, local: Point) -> Point {
    position.offset(Point::new(local.x, -local.y).rotate(rotation))
}
/// Assembly side for a placed footprint: back when every SMD pad sits on back copper only.
pub fn footprint_assembly_side(f: &Footprint) -> &'static str {
    let back = f.pads.iter().any(|pad| {
        pad.geometry.as_ref().is_some_and(|g| {
            g.pad_type == "smd"
                && !g.layers.is_empty()
                && !g.layers.iter().any(|l| l.starts_with("F."))
        })
    });
    if back { "back" } else { "front" }
}
/// Index of a copper layer: 0 is top, the highest index is bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Layer(u8);

/// The design file format version this build writes. The migration chain in
/// the io crate reads older ones up to this.
pub const FORMAT_VERSION: u32 = 5;

/// Maximum copper layers the document model supports.
pub const MAX_COPPER_LAYERS: u8 = 32;

impl Layer {
    /// Top outer copper (stack index 0).
    #[allow(clippy::upper_case_acronyms, non_upper_case_globals)]
    pub const Front: Layer = Layer(0);
    /// Bottom outer copper (stack index 1 in the default two-layer stack).
    #[allow(clippy::upper_case_acronyms, non_upper_case_globals)]
    pub const Back: Layer = Layer(1);

    /// Builds a copper layer from its stack index; rejects at or above [`MAX_COPPER_LAYERS`].
    pub fn from_index(index: u8) -> Result<Self, String> {
        if index >= MAX_COPPER_LAYERS {
            Err(format!(
                "copper layer index must be below {MAX_COPPER_LAYERS}"
            ))
        } else {
            Ok(Layer(index))
        }
    }

    /// Stack index (0 is top).
    pub fn index(self) -> u8 {
        self.0
    }

    /// Legacy two-layer shorthand; prefer [`Project::layer_name`] when the
    /// stackup may carry inner copper.
    pub fn name(self) -> &'static str {
        match self.0 {
            0 => "F.Cu",
            1 => "B.Cu",
            _ => "F.Cu",
        }
    }

    /// Plain-English layer name for people who have never seen copper-layer
    /// shorthand. Saved project files use stackup names via the I/O layer.
    pub fn label(self) -> &'static str {
        match self.0 {
            0 => "Top",
            1 => "Bottom",
            _ => "Inner",
        }
    }

    /// Read a copper layer from a file name: `F.Cu`, `B.Cu`, `L3` or `In2.Cu`.
    /// Inner and bottom names depend on the stackup, so importers prefer
    /// `Project::resolve_copper_layer`.
    pub fn from_file_str(s: &str) -> Result<Self, String> {
        let s = s.trim();
        if s.is_empty() {
            return Err("copper layer name is empty".into());
        }
        if let Some(count) = layer_names::current_count()
            && let Some(i) = layer_names::stackup_index(s, count)
        {
            return Layer::from_index(i);
        }
        if s == "F.Cu" {
            return Ok(Layer::Front);
        }
        if s == "B.Cu" {
            return Ok(Layer::Back);
        }
        if let Some(rest) = s.strip_prefix('L')
            && let Ok(n) = rest.parse::<u32>()
            && (1..=MAX_COPPER_LAYERS as u32).contains(&n)
        {
            return Layer::from_index((n - 1) as u8);
        }
        if let Some(rest) = s.strip_prefix("In").and_then(|r| r.strip_suffix(".Cu"))
            && let Ok(n) = rest.parse::<u8>()
            && n > 0
            && n < MAX_COPPER_LAYERS
        {
            return Layer::from_index(n);
        }
        Err(format!("unknown copper layer {s:?}"))
    }

    fn to_file_str(self) -> String {
        if let Some(count) = layer_names::current_count()
            && let Some(name) = layer_names::stackup_name(self.0, count)
        {
            name
        } else if self.0 == 0 {
            "F.Cu".into()
        } else if self.0 == 1 {
            "B.Cu".into()
        } else {
            format!("In{}.Cu", self.0)
        }
    }
}

impl Serialize for Layer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_file_str())
    }
}

impl<'de> Deserialize<'de> for Layer {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct LayerVisitor;
        impl Visitor<'_> for LayerVisitor {
            type Value = Layer;
            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a copper layer name such as F.Cu, B.Cu, In1.Cu or L1")
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Layer, E> {
                Layer::from_file_str(v).map_err(de::Error::custom)
            }
        }
        deserializer.deserialize_str(LayerVisitor)
    }
}
/// A copper segment on one layer, straight or along a recorded arc.
///
/// # Rules
/// - Endpoints, width and optional arc midpoint are in millimetres.
/// - Belongs to exactly one net for connectivity and clearance checks.
///
/// # Dependencies
/// - crates/geom/src/lib.rs
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Track {
    /// Stable id within the board.
    pub id: Id,
    /// Net this track conducts.
    pub net: Id,
    /// Start vertex in board coordinates, in millimetres.
    pub start: Point,
    /// End vertex in board coordinates, in millimetres.
    pub end: Point,
    /// Copper width in millimetres.
    pub width: f64,
    /// Copper layer the segment is etched on.
    pub layer: Layer,
    /// Midpoint of a circular arc through start and end; absent means a
    /// straight segment.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arc: Option<Point>,
    /// Source subtrees of an imported file this model has no field for, kept
    /// as text and written back on export. Empty for natively made objects.
    #[serde(default, skip_serializing_if = "PreservedSource::is_empty")]
    pub preserved: PreservedSource,
}
impl Track {
    /// The circular arc if the track stores a usable midpoint.
    pub fn curve(&self) -> Option<pcbcraft_geom::Arc> {
        pcbcraft_geom::arc_through(self.start, self.arc?, self.end)
    }
    /// Routed length in millimetres: the arc if curved, the chord otherwise.
    pub fn length(&self) -> f64 {
        self.curve()
            .map_or_else(|| self.start.distance(self.end), |arc| arc.length())
    }
}
/// A plated via. With no span it joins the top and bottom copper layers; a
/// span limits it to the copper layers from `from_layer` down to `to_layer`
/// (blind when one end is an outer layer, buried when neither is). It
/// conducts only on the layers in its span.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Via {
    /// Stable id within the board.
    pub id: Id,
    /// Net the via belongs to; 0 means no net yet (a stitching or thermal
    /// via assigned later), which the design checks report.
    pub net: Id,
    /// Centre position in millimetres.
    pub position: Point,
    /// Outer copper pad diameter in millimetres.
    pub diameter: f64,
    /// Drilled hole diameter in millimetres; zero keeps an unplated blind hole.
    pub drill: f64,
    /// Source subtrees of an imported file this model has no field for, kept
    /// as text and written back on export. Empty for natively made objects.
    #[serde(default, skip_serializing_if = "PreservedSource::is_empty")]
    pub preserved: PreservedSource,
    /// Upper end of the copper span; none means the top layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_layer: Option<Layer>,
    /// Lower end of the copper span; none means the bottom layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to_layer: Option<Layer>,
    /// How this via is protected from the board face, or `None` to follow the
    /// board default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covering: Option<ViaCovering>,
    /// How the bottom face is protected when it differs from the top; none
    /// means the bottom follows the top (or the board default), which is how
    /// every file saved before this field existed reads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covering_bottom: Option<ViaCovering>,
    /// Back-drill setting for this via; none follows the net class default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrill: Option<BackDrill>,
}
/// How a via hole is protected, named after the seven types of the via
/// protection standard (IPC-4761). The types that close the hole under the
/// solder mask lose their mask opening on fabrication plots.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum ViaCovering {
    /// No protection: the mask opens around the hole.
    #[default]
    Open,
    /// Type I: mask tents the hole.
    Tented,
    /// Type II: mask tents and covers the hole.
    TentedCovered,
    /// Type III: the hole is plugged.
    Plugged,
    /// Type IV: the hole is plugged and covered.
    PluggedCovered,
    /// Type V: the hole is filled.
    Filled,
    /// Type VI: the hole is filled and covered.
    FilledCovered,
    /// Type VII: the hole is filled and capped with copper.
    FilledCapped,
}
impl ViaCovering {
    /// Every covering, in the order the standard lists them.
    pub const ALL: [ViaCovering; 8] = [
        ViaCovering::Open,
        ViaCovering::Tented,
        ViaCovering::TentedCovered,
        ViaCovering::Plugged,
        ViaCovering::PluggedCovered,
        ViaCovering::Filled,
        ViaCovering::FilledCovered,
        ViaCovering::FilledCapped,
    ];
    /// Short text for fabrication notes, for example `tented` or `filled and capped`.
    pub fn label(self) -> &'static str {
        match self {
            ViaCovering::Open => "open",
            ViaCovering::Tented => "tented",
            ViaCovering::TentedCovered => "tented and covered",
            ViaCovering::Plugged => "plugged",
            ViaCovering::PluggedCovered => "plugged and covered",
            ViaCovering::Filled => "filled",
            ViaCovering::FilledCovered => "filled and covered",
            ViaCovering::FilledCapped => "filled and capped",
        }
    }
    /// Command token, for example `tented_covered`.
    pub fn token(self) -> &'static str {
        match self {
            ViaCovering::Open => "open",
            ViaCovering::Tented => "tented",
            ViaCovering::TentedCovered => "tented_covered",
            ViaCovering::Plugged => "plugged",
            ViaCovering::PluggedCovered => "plugged_covered",
            ViaCovering::Filled => "filled",
            ViaCovering::FilledCovered => "filled_covered",
            ViaCovering::FilledCapped => "filled_capped",
        }
    }
    /// Whether the solder mask keeps an opening around the hole.
    pub fn keeps_mask_opening(self) -> bool {
        self == ViaCovering::Open
    }
}
impl Via {
    /// The covering that applies to this via: its own, else the board default.
    pub fn effective_covering(&self, board: &Board) -> ViaCovering {
        self.covering.unwrap_or(board.via_covering_default)
    }
    /// The covering of the bottom face: its own bottom setting, else the top
    /// face's covering.
    pub fn effective_covering_bottom(&self, board: &Board) -> ViaCovering {
        self.covering_bottom
            .unwrap_or_else(|| self.effective_covering(board))
    }
}
/// What a via is, derived from its span and the stackup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViaKind {
    /// Top to bottom.
    Through,
    /// One end on an outer layer.
    Blind,
    /// Both ends on inner layers.
    Buried,
    /// A short, shallow blind or buried via that a laser can drill.
    Micro,
}
impl ViaKind {
    /// Plain-language name.
    pub fn label(self) -> &'static str {
        match self {
            ViaKind::Through => "Through",
            ViaKind::Blind => "Blind",
            ViaKind::Buried => "Buried",
            ViaKind::Micro => "Micro",
        }
    }
}
/// Deepest span a via can have and still count as a micro via, in millimetres.
pub const MICRO_VIA_MAX_DEPTH: f64 = 0.25;
/// A solid copper region on one layer, bounded by a closed polygon and
/// belonging to a net. Same-net copper that falls inside the outline conducts
/// to the zone; the zone keeps its clearance from copper of other nets.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CopperZone {
    /// Stable id within the board.
    pub id: Id,
    /// Net this pour belongs to.
    pub net: Id,
    /// Copper layer the zone is poured on.
    pub layer: Layer,
    /// Closed outline in millimetres: at least three distinct vertices with the
    /// first vertex repeated last.
    pub outline: Vec<Point>,
    /// Closed outlines removed from this zone: copper of other nets, or empty
    /// board, inside a cutout never conducts through the zone.
    #[serde(default)]
    pub cutouts: Vec<Vec<Point>>,
    /// Whether the zone is poured. An unfilled zone is drawn as a bare
    /// outline and carries no copper: it neither conducts to net copper
    /// inside it nor demands clearance from it until it is filled again.
    #[serde(default = "poured")]
    pub filled: bool,
    /// Optional tag naming the tool that generated this copper, such as
    /// "teardrop", so the pass can find and redo its own shapes. Absent for
    /// hand-drawn zones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// Source subtrees of an imported file this model has no field for, kept
    /// as text and written back on export. Empty for natively made objects.
    #[serde(default, skip_serializing_if = "PreservedSource::is_empty")]
    pub preserved: PreservedSource,
    /// How the poured copper meets same-net copper inside the outline. Absent
    /// means the defaults: solid to vias, four spokes to plated pads, islands
    /// removed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pour: Option<ZonePour>,
}
/// How a poured zone meets one kind of same-net copper that sits inside its
/// outline.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ZoneConnect {
    /// Copper joins the zone directly, with no gap around it.
    #[default]
    Solid,
    /// Copper keeps a gap all round and joins through narrow spokes, so a
    /// soldering iron can heat the joint without draining the whole pour.
    Relief,
    /// Copper keeps a gap all round and does not join the zone at all.
    None,
}
impl ZoneConnect {
    /// Whether copper of this kind joins the pour through thermal spokes.
    pub fn relief(self) -> bool {
        matches!(self, Self::Relief)
    }
}
/// What a pour does with copper that touches nothing of its own net: a
/// detached piece that a fab etch bath can lift off the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneIslands {
    /// Keep every detached piece and report it.
    Keep,
    /// Drop every detached piece from the fill.
    #[default]
    Remove,
    /// Keep detached pieces at least this many square millimetres, so a large
    /// deliberate shield stays and crumbs go.
    RemoveBelow(f64),
}
/// Per-zone pour settings: how the fill meets same-net copper, how narrow a
/// neck may survive, and what happens to detached copper.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ZonePour {
    /// How plated through-hole pads inside the zone join the pour.
    #[serde(default)]
    pub pad_connect: ZoneConnect,
    /// How vias inside the zone join the pour.
    #[serde(default)]
    pub via_connect: ZoneConnect,
    /// Gap between pad copper and the pour, in millimetres, when a pad joins
    /// through spokes or not at all.
    #[serde(default = "pour_gap")]
    pub relief_gap: f64,
    /// Width of each thermal spoke, in millimetres.
    #[serde(default = "pour_spoke")]
    pub spoke_width: f64,
    /// Spokes per pad: two or four, aligned to the pad rotation.
    #[serde(default = "pour_spokes")]
    pub spokes: u8,
    /// Narrowest copper the pour keeps, in millimetres: narrower necks are
    /// removed before the fill ships. Absent means the narrowest track already
    /// on the board, so a pour is never thinner than allowed copper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f64>,
    /// What happens to copper that touches nothing of its own net.
    #[serde(default)]
    pub islands: ZoneIslands,
}
fn pour_gap() -> f64 {
    0.25
}
fn pour_spoke() -> f64 {
    0.3
}
fn pour_spokes() -> u8 {
    4
}
impl Default for ZonePour {
    fn default() -> Self {
        Self {
            pad_connect: ZoneConnect::Relief,
            via_connect: ZoneConnect::Solid,
            relief_gap: pour_gap(),
            spoke_width: pour_spoke(),
            spokes: pour_spokes(),
            min_width: None,
            islands: ZoneIslands::Remove,
        }
    }
}
impl ZonePour {
    /// True when every setting is finite and inside the bounds a pour accepts.
    pub fn valid(&self) -> bool {
        self.relief_gap.is_finite()
            && (0.05..=2.0).contains(&self.relief_gap)
            && self.spoke_width.is_finite()
            && (0.05..=5.0).contains(&self.spoke_width)
            && matches!(self.spokes, 2 | 4)
            && self
                .min_width
                .is_none_or(|w| w.is_finite() && (0.05..=5.0).contains(&w))
            && match self.islands {
                ZoneIslands::Keep | ZoneIslands::Remove => true,
                ZoneIslands::RemoveBelow(area) => {
                    area.is_finite() && (0.0..=10_000.0).contains(&area)
                }
            }
    }
}
impl CopperZone {
    /// The pour settings in force: the zone's own, or the defaults when it
    /// carries none.
    pub fn pour_settings(&self) -> ZonePour {
        self.pour.unwrap_or_default()
    }
    /// True when this zone is generated copper, such as a teardrop, rather
    /// than an area the designer drew.
    pub fn is_generated(&self) -> bool {
        self.kind.as_deref() == Some("teardrop")
    }
}
/// A rectangular area that silences one check code for objects inside it.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct RuleRegion {
    /// Lower-left corner in millimetres.
    pub x: f64,
    /// Lower edge in millimetres.
    pub y: f64,
    /// Extent in millimetres; must be positive.
    pub width: f64,
    /// Height in millimetres; must be positive.
    pub height: f64,
}

impl RuleRegion {
    /// Corners of the axis-aligned rectangle in storage order.
    pub fn axis_corners(self) -> [Point; 4] {
        [
            Point::new(self.x, self.y),
            Point::new(self.x + self.width, self.y),
            Point::new(self.x + self.width, self.y + self.height),
            Point::new(self.x, self.y + self.height),
        ]
    }
}
/// A text label drawn on the board, such as an assembly note or a marking.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BoardText {
    /// Stable id within the board.
    pub id: Id,
    /// The exact string to draw.
    pub text: String,
    /// Anchor position in millimetres: the lower-left of the first glyph.
    pub position: Point,
    /// Glyph height in millimetres.
    pub size: f64,
    /// Board side the label belongs to.
    pub layer: Layer,
    /// Text rotation in degrees about the anchor.
    #[serde(default)]
    pub rotation: f64,
    /// The component whose reference, value, footprint name and field keys
    /// resolve `${...}` tokens in this text at draw and export time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub component: Option<Id>,
}
/// Settings for a UV flatbed printer that registers artwork on a camera photo.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct UvPrinterProfile {
    pub name: String,
    pub bed_width_mm: f64,
    pub bed_height_mm: f64,
    #[serde(default = "default_uv_dpi_options")]
    pub dpi_options: Vec<u32>,
    #[serde(default = "default_uv_white_choke")]
    pub white_choke_mm: f64,
    #[serde(default = "default_uv_bleed")]
    pub default_bleed_mm: f64,
    #[serde(default = "default_uv_pad_clearance")]
    pub pad_clearance_mm: f64,
    pub min_text_height_mm: f64,
    pub min_stroke_mm: f64,
    #[serde(default = "default_uv_channels")]
    pub channels: Vec<String>,
    pub max_substrate_height_mm: f64,
    #[serde(default = "default_uv_registration")]
    pub registration: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_colour: Option<String>,
}

fn default_uv_dpi_options() -> Vec<u32> {
    vec![720, 1440]
}

fn default_uv_white_choke() -> f64 {
    0.2
}

fn default_uv_bleed() -> f64 {
    0.3
}

fn default_uv_pad_clearance() -> f64 {
    0.15
}

fn default_uv_channels() -> Vec<String> {
    vec!["cmyk".into(), "white".into(), "gloss".into()]
}

fn default_uv_registration() -> String {
    "camera_photo".into()
}

impl UvPrinterProfile {
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() || self.name.len() > 64 {
            return Err("uv printer profile name must be 1 to 64 bytes".into());
        }
        if !(50.0..=2000.0).contains(&self.bed_width_mm)
            || !(50.0..=2000.0).contains(&self.bed_height_mm)
        {
            return Err("uv printer bed size is out of range".into());
        }
        if self.dpi_options.is_empty() || self.dpi_options.len() > 8 {
            return Err("uv printer needs one to eight dpi choices".into());
        }
        if self.dpi_options.iter().any(|d| *d < 300 || *d > 4800) {
            return Err("uv printer dpi choices must be between 300 and 4800".into());
        }
        if !(0.0..=2.0).contains(&self.white_choke_mm) {
            return Err("white underbase choke must be between 0 and 2 mm".into());
        }
        if !(0.0..=5.0).contains(&self.default_bleed_mm) {
            return Err("default bleed must be between 0 and 5 mm".into());
        }
        if !(0.0..=1.0).contains(&self.pad_clearance_mm) {
            return Err("pad clearance must be between 0 and 1 mm".into());
        }
        if !(0.2..=5.0).contains(&self.min_text_height_mm) {
            return Err("minimum text height is out of range".into());
        }
        if !(0.05..=1.0).contains(&self.min_stroke_mm) {
            return Err("minimum stroke width is out of range".into());
        }
        if self.channels.is_empty() || self.channels.len() > 8 {
            return Err("uv printer channel list is out of range".into());
        }
        if !(1.0..=200.0).contains(&self.max_substrate_height_mm) {
            return Err("max substrate height is out of range".into());
        }
        if self.registration.len() > 64 {
            return Err("registration method name is too long".into());
        }
        Ok(())
    }

    pub fn allows_dpi(&self, dpi: u32) -> bool {
        self.dpi_options.contains(&dpi)
    }

    pub fn has_gloss_channel(&self) -> bool {
        self.channels.iter().any(|c| c == "gloss")
    }
}

/// Default profile for the eufyMake E1 UV flatbed (330 by 420 mm bed).
pub fn eufymake_e1_uv_printer() -> UvPrinterProfile {
    UvPrinterProfile {
        name: "eufyMake E1".into(),
        bed_width_mm: 330.0,
        bed_height_mm: 420.0,
        dpi_options: default_uv_dpi_options(),
        white_choke_mm: default_uv_white_choke(),
        default_bleed_mm: default_uv_bleed(),
        pad_clearance_mm: default_uv_pad_clearance(),
        min_text_height_mm: 1.0,
        min_stroke_mm: 0.12,
        channels: default_uv_channels(),
        max_substrate_height_mm: 60.0,
        registration: default_uv_registration(),
        mask_colour: None,
    }
}
/// Every export kind a saved output job may name, in the order the UI lists
/// them. This is the one list; validation, the engine schema and the job
/// runner all read it.
pub const OUTPUT_KINDS: [&str; 39] = [
    "gerbers",
    "netlist",
    "bom",
    "placement",
    "dxf",
    "cmp",
    "idf",
    "vrml",
    "step",
    "pdf",
    "svg",
    "ipc2581",
    "dsn",
    "ipc356",
    "gencad",
    "hyperlynx",
    "plot",
    "report",
    "ps",
    "odb",
    "hpgl",
    "stackup",
    "drill_chart",
    "stats",
    "compliance_report",
    "layer_plots",
    "conformal_coat",
    "panel",
    "raster",
    "laser_job",
    "uv_print",
    "spice",
    "si_net_results",
    "impedance_table",
    "touchstone",
    "bring_up",
    "firmware_target",
    "assembly_drawing",
    "fab_drawing",
];
/// How many export kinds one output job may hold. It is larger than the kind
/// list so a single job can still ask for every file a board needs.
pub const MAX_OUTPUT_KINDS: usize = 40;
/// A named fabrication output recipe: the export kinds a job writes when it
/// runs.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct OutputJob {
    /// Display name of this fabrication output recipe (1 to 64 non-blank bytes).
    pub name: String,
    /// Export kinds, each one of [`OUTPUT_KINDS`].
    pub kinds: Vec<String>,
}
impl OutputJob {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && !self.kinds.is_empty()
            && self.kinds.len() <= MAX_OUTPUT_KINDS
            && self
                .kinds
                .iter()
                .all(|k| OUTPUT_KINDS.contains(&k.as_str()))
    }
}
/// A regenerable fabrication or assembly output file tracked for staleness.
///
/// Each record stores the output location under the make folder, last revision, and content hash.
/// The engine compares hashes to detect stale files.
///
/// # Rules
/// - `kind` is one of `ARTIFACT_KINDS`. `path` is relative with no `..`.
/// - `settings` stays within 4096 serialized bytes.
///
/// # Dependencies
/// - crates/io/src/generate.rs (turns a record into bytes)
/// - crates/engine/src/artifacts.rs (owns the commands that edit it)
///
/// # Do not
/// - Store absolute paths or generated bytes in the record.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Artifact {
    /// Stable id of the artifact record.
    pub id: Id,
    /// Name shown in the list of outputs.
    pub name: String,
    /// Artifact kind, one of the names in the kind table below.
    pub kind: String,
    /// Layers the output covers; empty means the kind's default set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<String>,
    /// Kind-specific settings, checked when the output is generated.
    #[serde(default)]
    pub settings: serde_json::Value,
    /// Machine profile id for outputs that target a machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<String>,
    /// Where the output is written, relative to the project folder.
    pub path: String,
    /// Design revision the output was last generated at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_at_revision: Option<u64>,
    /// Hash of the last generated output, used to tell when it is stale.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub generated_hash: Option<String>,
    /// Name of the older output job this record was migrated from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
}
/// The artifact kinds a record may name. Some have no writer yet; `generate`
/// refuses those with the issue that tracks them.
///
/// # Rules
/// - Exact lowercase strings; saved files depend on them.
///
/// # Dependencies
/// - `crates/io/src/generate.rs` dispatches on these.
///
/// # Do not
/// - Rename or remove a kind that saved projects may hold.
pub const ARTIFACT_KINDS: &[&str] = &[
    "copper_plot",
    "mask_plot",
    "silk_plot",
    "paste_plot",
    "profile_plot",
    "drill_plated",
    "drill_unplated",
    "drill_map",
    "placement",
    "placement_job",
    "placement_yy1",
    "bom",
    "assembly_drawing",
    "fab_drawing",
    "raster_image",
    "isolation_gcode",
    "drill_gcode",
    "outline_gcode",
    "stencil",
    "laser_path",
    "conformal_coat_plot",
    "package",
];
const ARTIFACT_SETTINGS_MAX: usize = 4096;
impl Artifact {
    /// True when `kind` is one of `ARTIFACT_KINDS`.
    pub fn kind_valid(kind: &str) -> bool {
        ARTIFACT_KINDS.contains(&kind)
    }
    /// Serialized size of `settings`, used for the 4096 byte limit.
    pub fn settings_bytes(settings: &serde_json::Value) -> usize {
        match serde_json::to_vec(settings) {
            Ok(bytes) => bytes.len(),
            Err(_) => usize::MAX,
        }
    }
    /// True for a relative path of 1 to 256 bytes with no backslash, no leading
    /// slash and no `..` segment, so an export cannot leave the make folder.
    pub fn path_valid(path: &str) -> bool {
        if path.is_empty() || path.len() > 256 || path.contains('\\') {
            return false;
        }
        if path.starts_with('/') || path.starts_with("//") {
            return false;
        }
        for segment in path.split('/') {
            if segment == ".." {
                return false;
            }
        }
        true
    }
    fn hash_valid(hash: &str) -> bool {
        hash.len() == 64
            && hash
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
    /// True for the two names of the pick and place job output.
    ///
    /// # Rules
    /// - `placement_job` is the name to write; `placement_yy1` is its alias for one release.
    ///
    /// # Dependencies
    /// - crates/io/src/generate.rs (writes both kinds the same way)
    ///
    /// # Do not
    /// - Branch on the alias anywhere else; ask this instead.
    pub fn is_placement_job_kind(kind: &str) -> bool {
        matches!(kind, "placement_job" | "placement_yy1")
    }
    /// True when the placement job settings object only uses known keys and
    /// bounded values. Omitted keys use the same defaults as `placement_job.export`.
    pub fn placement_yy1_settings_valid(settings: &serde_json::Value) -> bool {
        let Some(obj) = settings.as_object() else {
            return false;
        };
        const KEYS: &[&str] = &["side", "layout", "variant", "include_dnp_as_skip"];
        for key in obj.keys() {
            if !KEYS.iter().any(|allowed| allowed == &key.as_str()) {
                return false;
            }
        }
        let side = obj.get("side").and_then(|v| v.as_str()).unwrap_or("top");
        if !matches!(side, "top" | "bottom" | "both") {
            return false;
        }
        let layout = obj
            .get("layout")
            .and_then(|v| v.as_str())
            .unwrap_or("native");
        if !matches!(layout, "native" | "import") {
            return false;
        }
        if obj.get("variant").is_some_and(|v| {
            !v.is_string() || v.as_str().is_none_or(|s| s.is_empty() || s.len() > 64)
        }) {
            return false;
        }
        obj.get("include_dnp_as_skip")
            .is_none_or(serde_json::Value::is_boolean)
    }
    /// True when every field is within its bound: name, kind, layers,
    /// settings, machine, path, hash and job. `Project::validate` and the
    /// engine commands both rely on it.
    pub fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 128
            && Self::kind_valid(&self.kind)
            && self.layers.len() <= 32
            && self.layers.iter().all(|l| !l.is_empty() && l.len() <= 64)
            && Self::settings_bytes(&self.settings) <= ARTIFACT_SETTINGS_MAX
            && self
                .machine
                .as_ref()
                .is_none_or(|m| !m.is_empty() && m.len() <= 64)
            && Self::path_valid(&self.path)
            && self
                .generated_hash
                .as_ref()
                .is_none_or(|h| Self::hash_valid(h))
            && self
                .job
                .as_ref()
                .is_none_or(|j| !j.is_empty() && j.len() <= 64)
            && (!Self::is_placement_job_kind(&self.kind)
                || (self.machine.is_some()
                    && self.path.ends_with('/')
                    && Self::placement_yy1_settings_valid(&self.settings)))
    }
}
/// Maps a legacy output job kind to its artifact kind and default path.
/// Returns `None` for a kind with no artifact equivalent.
///
/// # Rules
/// - Paths match the table in issue #387 so migrated jobs write familiar files.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` for `Project::migrate_output_jobs_to_artifacts` below.
///
/// # Do not
/// - Use it for new outputs; add an artifact kind instead.
pub fn legacy_output_kind_to_artifact(job_kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match job_kind {
        "gerbers" => ("package", "gerber/"),
        "bom" => ("bom", "bom.csv"),
        "placement" => ("placement", "placement.txt"),
        "drill_chart" => ("drill_map", "board-drill-tools.csv"),
        "pdf" => ("package", "board.pdf"),
        "svg" => ("package", "board.svg"),
        "odb" => ("package", "board.odb.zip"),
        "ipc2581" => ("package", "board.xml"),
        "netlist" => ("package", "pcb-netlist.net"),
        "dxf" => ("package", "pcb.dxf"),
        "cmp" => ("package", "pcb.cmp"),
        "idf" => ("package", "board.idf"),
        "vrml" => ("package", "board.wrl"),
        "step" => ("package", "board.step"),
        "dsn" => ("package", "pcb.dsn"),
        "ipc356" => ("package", "test.brd"),
        "gencad" => ("package", "board.gencad"),
        "hyperlynx" => ("package", "netlist.csv"),
        "plot" => ("package", "plot-report.csv"),
        "report" => ("package", "board-report.txt"),
        "ps" => ("package", "pcb.ps"),
        "hpgl" => ("package", "board.hpgl"),
        "stackup" => ("package", "board-stackup.txt"),
        "stats" => ("package", "board-stats.csv"),
        "compliance_report" => ("package", "compliance-report.md"),
        "spice" => ("package", "schematic.cir"),
        "si_net_results" => ("package", "si-net-results.csv"),
        "impedance_table" => ("package", "impedance-table.csv"),
        "touchstone" => ("package", "touchstone.s2p"),
        _ => return None,
    })
}
impl Project {
    /// Creates one artifact per entry of each output job when the project has
    /// jobs but no artifacts. Generated fields stay unset so each starts stale.
    ///
    /// # Rules
    /// - A no-op once any artifact exists; ids are taken from `next_id`.
    ///
    /// # Dependencies
    /// - `crates/io/src/generate.rs` `migrate_loaded_project` calls it on load.
    ///
    /// # Do not
    /// - Remove the legacy `output_jobs`; they stay until retired.
    pub fn migrate_output_jobs_to_artifacts(&mut self, next_id: &mut Id) -> Result<(), String> {
        if !self.artifacts.is_empty() || self.output_jobs.is_empty() {
            return Ok(());
        }
        for job in &self.output_jobs {
            for kind in &job.kinds {
                let Some((artifact_kind, path)) = legacy_output_kind_to_artifact(kind) else {
                    continue;
                };
                let name = if job.kinds.len() == 1 {
                    job.name.clone()
                } else {
                    format!("{} {}", job.name, kind)
                };
                if name.len() > 128 {
                    return Err("migrated artifact name exceeds 128 bytes".into());
                }
                if self.artifacts.len() >= MAX_ITEMS {
                    return Err("artifact limit reached (2048)".into());
                }
                let id = *next_id;
                if id == 0 || id > u32::MAX as u64 {
                    return Err("artifact id out of range".into());
                }
                *next_id = next_id.saturating_add(1);
                self.artifacts.push(Artifact {
                    id,
                    name,
                    kind: artifact_kind.into(),
                    layers: vec![],
                    settings: serde_json::Value::Object(Default::default()),
                    machine: None,
                    path: path.into(),
                    generated_at_revision: None,
                    generated_hash: None,
                    job: Some(job.name.clone()),
                });
            }
        }
        Ok(())
    }

    /// Turns legacy `fab_drawing` records at `board.pdf` into `package` records
    /// when their job still lists the `pdf` export kind.
    ///
    /// # Rules
    /// - Only records linked to a job that names `pdf` change; edited paths on
    ///   other kinds are untouched.
    /// - A record whose path was edited away from `board.pdf` stays `fab_drawing`
    ///   and does not stand in for `pdf`.
    /// - Intentional records on format 5 files are preserved; readers call this
    ///   only when the file still records format 4 or older.
    ///
    /// # Dependencies
    /// - `crates/io/src/migrate.rs` `parse_project` calls this on load.
    /// - `crates/io/src/generate.rs` `migrate_loaded_project` calls this on load.
    ///
    /// # Do not
    /// - Rewrite records the user attached to a `fab_drawing` job kind alone.
    /// - Run on a format 5 file.
    pub fn migrate_legacy_pdf_fab_drawing_artifacts(&mut self) {
        let pdf_jobs: std::collections::HashSet<String> = self
            .output_jobs
            .iter()
            .filter(|job| job.kinds.iter().any(|kind| kind == "pdf"))
            .map(|job| job.name.clone())
            .collect();
        for art in &mut self.artifacts {
            if art.kind != "fab_drawing" || art.path != "board.pdf" {
                continue;
            }
            let Some(job) = art.job.as_deref() else {
                continue;
            };
            if pdf_jobs.contains(job) {
                art.kind = "package".into();
            }
        }
    }

    /// Rewrites bottom-mounted footprint artwork that still uses bottom-side
    /// layer names from an older import into top-authored graphics.
    ///
    /// # Rules
    /// - A no-op when every back footprint already stores only `F.` artwork layers.
    ///
    /// # Dependencies
    /// - `crates/io/src/migrate.rs` `parse_project` calls this only when the file version is below 4.
    ///
    /// # Do not
    /// - Touch graphics on parts mounted on the top.
    pub fn migrate_bottom_footprint_board_graphics(&mut self) {
        let backs: Vec<Id> = self
            .board
            .footprints
            .iter()
            .filter(|fp| fp.board_side() == Layer::Back)
            .map(|fp| fp.component)
            .collect();
        for component_id in backs {
            let Some(c) = self.components.iter_mut().find(|c| c.id == component_id) else {
                continue;
            };
            let Some(lib) = c.library_footprint.as_mut() else {
                continue;
            };
            let flip = |layer: &str| layer.starts_with("B.");
            if !lib
                .definition
                .graphics
                .iter()
                .any(|g| footprint_graphic_layer(g).is_some_and(flip))
            {
                continue;
            }
            lib.definition.graphics = lib
                .definition
                .graphics
                .iter()
                .map(|g| {
                    if footprint_graphic_layer(g).is_some_and(flip) {
                        top_authored_graphic_from_bottom_board(g.clone())
                    } else {
                        g.clone()
                    }
                })
                .collect();
        }
    }
}

fn footprint_graphic_layer(graphic: &pcbcraft_library::Graphic) -> Option<&str> {
    use pcbcraft_library::Graphic as G;
    match graphic {
        G::Line { layer, .. }
        | G::Rectangle { layer, .. }
        | G::Circle { layer, .. }
        | G::Arc { layer, .. }
        | G::Polyline { layer, .. }
        | G::Text { layer, .. } => Some(layer.as_str()),
    }
}

/// A net tie: two touching round pads that bridge exactly two nets at one
/// point, used to split a plane while keeping a single controlled crossing.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct NetTie {
    /// Stable id of this tie.
    pub id: Id,
    /// The two nets this tie bridges; they must differ.
    pub net_a: Id,
    /// Second net of the pair; must differ from `net_a`.
    pub net_b: Id,
    /// Centre of the bridge, midway between the two pads, in millimetres.
    pub position: Point,
    /// Angle of the pad-to-pad axis in degrees from the x axis.
    #[serde(default)]
    pub rotation: f64,
    /// Diameter of each of the two round pads, in millimetres.
    pub diameter: f64,
}
impl NetTie {
    fn valid(&self) -> bool {
        self.position.valid()
            && (0.3..=20.0).contains(&self.diameter)
            && self.rotation.is_finite()
            && self.net_a != self.net_b
    }
}
/// A named reference point on the board, usually a mounting hole centre, that
/// is written into the mechanical outputs so an enclosure can be aligned to it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Datum {
    /// Stable id of this datum.
    pub id: Id,
    /// Name, 1 to 32 letters, digits, `_` or `-`, unique on the board.
    pub name: String,
    /// Position in millimetres; ignored while `hole` is set, because the
    /// datum then sits at the centre of that hole.
    pub position: Point,
    /// Hole whose centre this datum follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<Id>,
}
impl Datum {
    /// Most datums one board carries.
    pub const MAX: usize = 64;
    /// A datum name is 1 to 32 characters from letters, digits, `_` and `-`.
    pub fn name_valid(name: &str) -> bool {
        (1..=32).contains(&name.len())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    }
}
/// How the enclosure reference body was imported.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum EnclosureSourceFormat {
    Step,
    Gltf,
    Obj,
}
/// Cached axis-aligned bounds of an enclosure body in millimetres.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EnclosureBounds {
    pub min: [f64; 3],
    pub max: [f64; 3],
}
impl EnclosureBounds {
    pub fn valid(&self) -> bool {
        self.min
            .iter()
            .chain(self.max.iter())
            .all(|v| v.is_finite())
            && self.min[0] <= self.max[0]
            && self.min[1] <= self.max[1]
            && self.min[2] <= self.max[2]
    }
}
fn enclosure_identity_transform() -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}
/// Helpers shared by enclosure placement checks.
pub struct EnclosureRef;
impl EnclosureRef {
    pub fn transform_valid(m: &[f64; 16]) -> bool {
        m.iter().all(|v| v.is_finite())
    }
}
/// An optical assembly mark: a bare copper circle, usually 1 mm, that the
/// pick-and-place camera uses to locate and orient the board.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Fiducial {
    /// Stable id of this mark.
    pub id: Id,
    /// Centre of the mark, in millimetres.
    pub position: Point,
    /// Diameter of the copper disc, in millimetres.
    pub diameter: f64,
    /// Copper layer the mark sits on.
    #[serde(default = "front_layer")]
    pub layer: Layer,
}
impl Fiducial {
    fn valid(&self) -> bool {
        self.position.valid() && (0.2..=10.0).contains(&self.diameter)
    }
}
fn front_layer() -> Layer {
    Layer::Front
}
/// An unplated through hole: a drill that passes through the board without
/// plating or a net. A round drill carries one centre; a slot carries a
/// second centre in `end` and is routed as a capsule of `diameter` width
/// between the two.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Hole {
    /// Stable id of this hole.
    pub id: Id,
    /// Drill centre, or the near centre of a slot, in millimetres.
    pub position: Point,
    /// Drill diameter in millimetres; for a slot this is its width.
    pub diameter: f64,
    /// Second centre of a slotted hole in millimetres, at least 0.01 mm from
    /// `position`. Absent for a round drill, so old designs keep loading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<Point>,
    /// Screw head diameter in millimetres for clearance under the head.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screw_head_diameter: Option<f64>,
    /// Washer outer diameter in millimetres for clearance under the washer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub washer_diameter: Option<f64>,
    /// Standoff shoulder diameter in millimetres for clearance under the body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standoff_diameter: Option<f64>,
}
impl Hole {
    /// The near centre of the drill: the circle centre for a round hole, or
    /// one end of a slot.
    pub fn start(&self) -> Point {
        self.position
    }
    /// The far centre of the drill: the same point for a round hole, the
    /// other end of the capsule for a slot.
    pub fn finish(&self) -> Point {
        self.end.unwrap_or(self.position)
    }
    /// True when the drill is a slot rather than a round hole.
    pub fn is_slot(&self) -> bool {
        self.end.is_some()
    }
    /// Centre of the drill: the circle centre, or the midpoint of a slot.
    pub fn center(&self) -> Point {
        let end = self.finish();
        Point::new(
            (self.position.x + end.x) / 2.0,
            (self.position.y + end.y) / 2.0,
        )
    }
    /// Overall length along the drill axis in millimetres: the diameter for a
    /// round hole, and the capsule length for a slot.
    pub fn length(&self) -> f64 {
        self.position.distance(self.finish()) + self.diameter
    }
    /// Builds a round hole with no mounting hardware diameters set.
    pub fn round(id: Id, position: Point, diameter: f64) -> Self {
        Self {
            id,
            position,
            diameter,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        }
    }
    /// Longest span a slot may cover between its two centres, in millimetres.
    pub const MAX_SPAN: f64 = 50.0;
    fn hardware_diameter_ok(v: Option<f64>) -> bool {
        v.is_none_or(|d| d.is_finite() && (0.001..=100.0).contains(&d))
    }
    fn valid(&self) -> bool {
        if !self.position.valid() || !(0.05..=25.0).contains(&self.diameter) {
            return false;
        }
        if !Self::hardware_diameter_ok(self.screw_head_diameter)
            || !Self::hardware_diameter_ok(self.washer_diameter)
            || !Self::hardware_diameter_ok(self.standoff_diameter)
        {
            return false;
        }
        match self.end {
            None => true,
            Some(end) => {
                end.valid() && (0.01..=Self::MAX_SPAN).contains(&self.position.distance(end))
            }
        }
    }
}
/// One physical board layer in stack order with role, thickness, and fab properties.
///
/// Fields after `copper_role` are optional and skipped when empty for byte-identical round-trips.
/// Accessors (`function`, `dk`, `df`) fall back to `kind` and the material table.
///
/// # Rules
/// - A stated `dk` or `df` overrides the named material's table value.
/// - `linked_copper` names the copper row a mask, silk, or paste row sits on.
///
/// # Dependencies
/// - crates/doc/src/material.rs (built-in material table)
///
/// # Do not
/// - Store derived values back into the record; derive them at read time.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct LayerRecord {
    /// Display name, for example "F.Cu", "Core" or "L2".
    pub name: String,
    /// Layer role: copper, core, prepreg, soldermask, silkscreen, paste or custom.
    pub kind: String,
    /// Layer thickness in millimetres.
    pub thickness: f64,
    /// Copper plane style for fabrication output: signal, plane, mixed or hatched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper_role: Option<String>,
    /// Layer function when it differs from the one implied by `kind`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub function: Option<String>,
    /// Face the layer belongs to: top, bottom, internal, both or none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub side: Option<String>,
    /// Polarity of the layer artwork: positive or negative.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub polarity: Option<String>,
    /// Name of a row in the built-in material table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Relative permittivity stated on this row (1 to 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dk: Option<f64>,
    /// Loss tangent stated on this row (0 to 1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub df: Option<f64>,
    /// Thickness tolerance in percent (0 to 50).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness_tol_pct: Option<f64>,
    /// Copper weight in ounces per square foot (0.1 to 10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub copper_weight_oz: Option<f64>,
    /// Copper foil type: rolled or electrodeposited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foil: Option<String>,
    /// The copper row this mask, silk or paste row sits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub linked_copper: Option<String>,
}
/// Layer roles a physical stack row may carry.
pub const LAYER_KINDS: [&str; 18] = [
    "copper",
    "core",
    "prepreg",
    "soldermask",
    "silkscreen",
    "paste",
    "custom",
    "adhesive",
    "coverlay",
    "stiffener",
    "peelable_mask",
    "carbon_ink",
    "gold_mask",
    "heatsink_mask",
    "silver_mask",
    "tin_mask",
    "plating",
    "finish",
];
/// Layer functions a record may state.
pub const LAYER_FUNCTIONS: [&str; 21] = [
    "signal",
    "plane",
    "mixed",
    "dielectric_core",
    "dielectric_prepreg",
    "soldermask",
    "silkscreen",
    "paste",
    "adhesive",
    "coverlay",
    "stiffener",
    "peelable_mask",
    "carbon_ink",
    "gold_mask",
    "heatsink_mask",
    "silver_mask",
    "tin_mask",
    "plating",
    "finish",
    "other",
    "none",
];
/// True when a stack row may name or default the copper layer it sits on.
pub fn layer_kind_names_copper(kind: &str) -> bool {
    matches!(
        kind,
        "soldermask"
            | "silkscreen"
            | "paste"
            | "custom"
            | "peelable_mask"
            | "gold_mask"
            | "carbon_ink"
            | "coverlay"
    )
}
/// Design roles an inner copper layer may carry: routing, ground plane or power plane.
pub const COPPER_LAYER_PLANE_ROLES: [&str; 3] = ["signal", "ground", "power"];

fn skip_copper_layer_roles(v: &[Option<String>]) -> bool {
    v.is_empty() || v.iter().all(|r| r.is_none())
}
impl LayerRecord {
    fn valid(&self) -> bool {
        let in_set =
            |v: &Option<String>, set: &[&str]| v.as_ref().is_none_or(|x| set.contains(&x.as_str()));
        let in_range = |v: Option<f64>, lo: f64, hi: f64| {
            v.is_none_or(|x| x.is_finite() && (lo..=hi).contains(&x))
        };
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && matches!(
                self.kind.as_str(),
                "copper"
                    | "core"
                    | "prepreg"
                    | "soldermask"
                    | "silkscreen"
                    | "paste"
                    | "custom"
                    | "adhesive"
                    | "coverlay"
                    | "stiffener"
                    | "peelable_mask"
                    | "carbon_ink"
                    | "gold_mask"
                    | "heatsink_mask"
                    | "silver_mask"
                    | "tin_mask"
                    | "plating"
                    | "finish"
            )
            && self.thickness.is_finite()
            && (0.0..=100.0).contains(&self.thickness)
            && in_set(&self.copper_role, &["signal", "plane", "mixed", "hatched"])
            && in_set(&self.function, &LAYER_FUNCTIONS)
            && in_set(&self.side, &["top", "bottom", "internal", "both", "none"])
            && in_set(&self.polarity, &["positive", "negative"])
            && in_set(&self.foil, &["rolled", "electrodeposited"])
            && self
                .material
                .as_ref()
                .is_none_or(|m| !m.trim().is_empty() && m.len() <= 64)
            && self
                .linked_copper
                .as_ref()
                .is_none_or(|m| !m.trim().is_empty() && m.len() <= 64)
            && in_range(self.dk, 1.0, 20.0)
            && in_range(self.df, 0.0, 1.0)
            && in_range(self.thickness_tol_pct, 0.0, 50.0)
            && in_range(self.copper_weight_oz, 0.1, 10.0)
    }
    /// Layer function: the stated one, else the one the role implies.
    pub fn function(&self) -> &str {
        if let Some(f) = &self.function {
            return f;
        }
        match self.kind.as_str() {
            "copper" => match self.copper_role.as_deref() {
                Some("plane") => "plane",
                Some("mixed") => "mixed",
                _ => "signal",
            },
            "core" => "dielectric_core",
            "prepreg" => "dielectric_prepreg",
            "soldermask" => "soldermask",
            "silkscreen" => "silkscreen",
            "paste" => "paste",
            kind @ ("adhesive" | "coverlay" | "stiffener" | "peelable_mask" | "carbon_ink"
            | "gold_mask" | "heatsink_mask" | "silver_mask" | "tin_mask" | "plating"
            | "finish") => kind,
            _ => "other",
        }
    }
    /// True for a core or prepreg row.
    pub fn is_dielectric(&self) -> bool {
        matches!(self.kind.as_str(), "core" | "prepreg")
    }
    /// Polarity: the stated one, else negative for a plane and positive otherwise.
    pub fn polarity(&self) -> &str {
        match (&self.polarity, self.function()) {
            (Some(p), _) => p,
            (None, "plane") => "negative",
            _ => "positive",
        }
    }
    /// Relative permittivity: the value stated on the row, else the named
    /// material's table value.
    pub fn dk(&self) -> Option<f64> {
        self.dk
            .or_else(|| self.material.as_deref().and_then(material).map(|m| m.dk))
    }
    /// Loss tangent: the value stated on the row, else the named material's
    /// table value.
    pub fn df(&self) -> Option<f64> {
        self.df
            .or_else(|| self.material.as_deref().and_then(material).map(|m| m.df))
    }
}
/// What a drawn layer tells a machine to do: a cutter follows cut and
/// perforation layers, a UV printer prints silk and mask layers, engrave
/// marks are laser-etched on the surface, fabrication layers show the
/// board outline for the fab, and "other" layers are reference or
/// documentation art.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum ArtKind {
    /// A cutter follows this layer.
    #[serde(rename = "cut")]
    Cut,
    /// A snap-off perforation a cutter or mill follows.
    #[serde(rename = "perforation")]
    Perforation,
    /// Custom silk a UV printer prints.
    #[serde(rename = "silk")]
    Silk,
    /// Custom solder mask a UV printer prints.
    #[serde(rename = "mask")]
    Mask,
    /// Laser-engraved marks on the board surface.
    #[serde(rename = "engrave")]
    Engrave,
    /// Board outline shown to the fabrication house.
    #[serde(rename = "fabrication")]
    Fabrication,
    /// Reference or documentation art; no machine job.
    #[serde(rename = "other")]
    Other,
}
impl ArtKind {
    /// Plain-English name of the job this layer gives a machine.
    pub fn label(self) -> &'static str {
        match self {
            Self::Cut => "cut line",
            Self::Perforation => "perforation",
            Self::Silk => "silk screen",
            Self::Mask => "solder mask",
            Self::Engrave => "engrave",
            Self::Fabrication => "fabrication",
            Self::Other => "drawing",
        }
    }
}
/// Shortest allowed stroke on a drawn layer, in millimetres.
pub const ART_STROKE_MIN_MM: f64 = 0.001;

/// True when every corner coordinate differs from every other.
pub fn art_vertices_distinct(points: &[Point]) -> bool {
    let distinct: BTreeSet<(u64, u64)> = points
        .iter()
        .map(|p| (p.x.to_bits(), p.y.to_bits()))
        .collect();
    distinct.len() == points.len()
}

fn art_line_endpoints_ok(start: Point, end: Point) -> bool {
    start.valid() && end.valid() && start.distance(end) >= ART_STROKE_MIN_MM
}

fn art_text_extent(text: &str, size: f64) -> (f64, f64) {
    let chars = text.chars().count().max(1) as f64;
    (chars * size * 0.55, size)
}

fn art_box_distance(at: Point, min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> f64 {
    let dx = if at.x < min_x {
        min_x - at.x
    } else if at.x > max_x {
        at.x - max_x
    } else {
        0.0
    };
    let dy = if at.y < min_y {
        min_y - at.y
    } else if at.y > max_y {
        at.y - max_y
    } else {
        0.0
    };
    (dx * dx + dy * dy).sqrt()
}

/// One figure drawn on a user layer, in board millimetres.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub enum ArtShape {
    /// A straight stroke between two points.
    Line { start: Point, end: Point },
    /// A rectangle outline, optionally rotated about its centre.
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        /// Turn in degrees about the rectangle centre.
        #[serde(default)]
        rotate: f64,
    },
    /// A circle outline.
    Circle { center: Point, radius: f64 },
    /// A closed outline through these points.
    Poly { points: Vec<Point> },
    /// Text drawn with the machine's pen.
    Text {
        at: Point,
        text: String,
        /// Cap height in millimetres.
        #[serde(default = "art_text_size")]
        size: f64,
        /// Turn in degrees about the anchor point.
        #[serde(default)]
        rotate: f64,
    },
}
impl ArtShape {
    /// The true circle this figure draws, when it is one, so a format with
    /// arcs or circle entities can keep it round instead of sampling it.
    pub fn circle(&self) -> Option<(Point, f64)> {
        match self {
            Self::Circle { center, radius } => Some((*center, *radius)),
            _ => None,
        }
    }

    /// A point that represents the figure for navigation and region tests.
    pub fn anchor(&self) -> Point {
        match self {
            Self::Line { start, .. } => *start,
            Self::Rect {
                x,
                y,
                width,
                height,
                ..
            } => Point::new(x + width / 2.0, y + height / 2.0),
            Self::Circle { center, .. } => *center,
            Self::Poly { points } => points.first().copied().unwrap_or_default(),
            Self::Text { at, .. } => *at,
        }
    }

    /// Minimum distance from a board point to this figure, for canvas picking.
    pub fn pick_distance(&self, at: Point) -> f64 {
        match self {
            Self::Line { start, end } => point_segment(at, *start, *end),
            Self::Circle { center, radius } => (at.distance(*center) - *radius).abs(),
            Self::Rect { .. } | Self::Poly { .. } => self
                .paths()
                .iter()
                .map(|path| {
                    if path.points.len() < 2 {
                        f64::INFINITY
                    } else if path.closed {
                        polygon_boundary_distance(at, &path.points)
                    } else {
                        path.points
                            .windows(2)
                            .map(|pair| point_segment(at, pair[0], pair[1]))
                            .fold(f64::INFINITY, f64::min)
                    }
                })
                .fold(f64::INFINITY, f64::min),
            Self::Text {
                at: anchor,
                text,
                size,
                ..
            } => {
                let (width, height) = art_text_extent(text, *size);
                art_box_distance(at, anchor.x, anchor.y, anchor.x + width, anchor.y + height)
            }
        }
    }

    /// The straight-line paths this figure draws, in board millimetres.
    pub fn paths(&self) -> Vec<ArtPath> {
        match self {
            Self::Line { start, end } => vec![ArtPath {
                points: vec![*start, *end],
                closed: false,
            }],
            Self::Rect {
                x,
                y,
                width,
                height,
                rotate,
            } => {
                let center = Point::new(x + width / 2.0, y + height / 2.0);
                let points = [
                    Point::new(*x, *y),
                    Point::new(x + width, *y),
                    Point::new(x + width, y + height),
                    Point::new(*x, y + height),
                ]
                .into_iter()
                .map(|c| center.offset(Point::new(c.x - center.x, c.y - center.y).rotate(*rotate)))
                .collect();
                vec![ArtPath {
                    points,
                    closed: true,
                }]
            }
            Self::Circle { center, radius } => vec![ArtPath {
                points: art_circle_points(*center, *radius),
                closed: true,
            }],
            Self::Poly { points } => {
                if points.len() < 2 {
                    return vec![];
                }
                vec![ArtPath {
                    points: points.clone(),
                    closed: true,
                }]
            }
            Self::Text { .. } => vec![],
        }
    }

    fn valid(&self) -> bool {
        match self {
            Self::Line { start, end } => art_line_endpoints_ok(*start, *end),
            Self::Rect {
                x,
                y,
                width,
                height,
                rotate,
            } => {
                x.is_finite()
                    && y.is_finite()
                    && (0.001..=1000.0).contains(width)
                    && (0.001..=1000.0).contains(height)
                    && rotate.is_finite()
                    && *x >= -1000.0
                    && *y >= -1000.0
                    && *x + *width <= 2000.0
                    && *y + *height <= 2000.0
            }
            Self::Circle { center, radius } => center.valid() && (0.001..=500.0).contains(radius),
            Self::Poly { points } => {
                (2..=64).contains(&points.len())
                    && points.iter().all(|pt| pt.valid())
                    && art_vertices_distinct(points)
            }
            Self::Text {
                at,
                text,
                size,
                rotate,
            } => {
                at.valid()
                    && !text.trim().is_empty()
                    && text.len() <= 128
                    && (0.2..=50.0).contains(size)
                    && rotate.is_finite()
            }
        }
    }
}
/// One polyline of a drawn figure, in board millimetres. Plotters, macros
/// and the screen all read figures through this so they agree on corners,
/// closure and circle sampling.
#[derive(Clone, Debug, PartialEq)]
pub struct ArtPath {
    /// The points to travel through, in order.
    pub points: Vec<Point>,
    /// True when the path returns to its first point.
    pub closed: bool,
}
impl ArtPath {
    /// Every point along this path, walking each segment at a physical step
    /// and placing the first mark at the start. Closed paths include the
    /// closing segment. Used to turn a perforation line into real holes.
    pub fn dots(&self, pitch: f64) -> Vec<Point> {
        const SAMPLES: usize = 100_000;
        let mut out = Vec::new();
        if !(pitch.is_finite() && pitch > 0.0) {
            return out;
        }
        let Some(first) = self.points.first().copied() else {
            return out;
        };
        out.push(first);
        let mut ring = self.points.clone();
        if self.closed {
            ring.push(first);
        }
        let mut next = pitch;
        let mut travelled = 0.0;
        for pair in ring.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
            if !len.is_finite() || len <= 0.0 {
                continue;
            }
            while travelled + len >= next {
                let t = (next - travelled) / len;
                out.push(Point::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
                if out.len() >= SAMPLES {
                    return out;
                }
                next += pitch;
            }
            travelled += len;
        }
        out
    }
}
/// Sample a circle into a ring of points, without repeating the first point.
fn art_circle_points(center: Point, radius: f64) -> Vec<Point> {
    const SEGMENTS: usize = 64;
    (0..SEGMENTS)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / SEGMENTS as f64;
            Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
        })
        .collect()
}
/// The surface a drawn silkscreen layer sits on. Silkscreen exists only on
/// the Top and the Bottom layer of a board, never on an inner layer, so these
/// two values are the only ones a drawn silkscreen layer can carry.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum ArtSide {
    /// The Top layer's silkscreen, read from above.
    #[default]
    #[serde(rename = "top")]
    Top,
    /// The Bottom layer's silkscreen, read from below.
    #[serde(rename = "bottom")]
    Bottom,
}
impl ArtSide {
    /// True for the default side, so saved files stay unchanged for top layers.
    pub fn is_top(&self) -> bool {
        *self == Self::Top
    }
}
/// A layer the designer draws: card outlines to cut, perforations to snap
/// along, custom silk screens, masks or reference art. Copper stays where it
/// is; these layers sit beside it and are plotted for laser, mill and
/// printer output.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ArtLayer {
    /// Stable id of this drawn layer.
    pub id: Id,
    /// Display name, unique per board, for example "Card Outline".
    pub name: String,
    /// What this layer tells a machine to do.
    #[serde(default = "art_kind_default")]
    pub kind: ArtKind,
    /// True draws the layer as evenly spaced dots: a perforation the board
    /// snaps along, or a light print guide.
    #[serde(default)]
    pub dotted: bool,
    /// Centre-to-centre distance between the dots of a dotted layer, in
    /// millimetres. Machines need a physical pitch; the screen dashes are a
    /// preview of this.
    #[serde(default = "art_dot_pitch")]
    pub dot_pitch: f64,
    /// Diameter of each dot of a dotted layer, in millimetres. A laser marks
    /// it, a mill drills it.
    #[serde(default = "art_dot_size")]
    pub dot_size: f64,
    /// False hides the layer everywhere on screen.
    #[serde(default = "art_visible")]
    pub visible: bool,
    /// The surface a silk layer sits on. Other kinds ignore it. The layer is
    /// painted only while that surface and its silkscreen are shown.
    #[serde(default, skip_serializing_if = "ArtSide::is_top")]
    pub side: ArtSide,
    /// The figures on this layer, in draw order.
    #[serde(default)]
    pub shapes: Vec<ArtShape>,
}
impl ArtLayer {
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && self.shapes.len() <= 512
            && self.shapes.iter().all(ArtShape::valid)
            && self.dot_pitch.is_finite()
            && (0.1..=20.0).contains(&self.dot_pitch)
            && self.dot_size.is_finite()
            && (0.05..=10.0).contains(&self.dot_size)
    }
}
fn art_visible() -> bool {
    true
}
fn art_dot_pitch() -> f64 {
    1.0
}
fn art_dot_size() -> f64 {
    0.5
}
fn art_text_size() -> f64 {
    1.0
}
fn art_kind_default() -> ArtKind {
    ArtKind::Other
}
fn board_finish() -> String {
    "HASL".into()
}
fn board_er() -> f64 {
    4.4
}
fn board_default_track_width() -> f64 {
    0.35
}
fn board_origin() -> Point {
    Point::default()
}
/// Which drawn layer plots as the conformal coating keep-out Gerber, and how
/// that file declares its name, side and polarity for the assembler.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ConformalCoatKeepout {
    /// Drawn layer whose figures become the keep-out plot.
    pub layer: Id,
    /// Gerber layer name carried in FileFunction, 1 to 48 bytes.
    pub plot_name: String,
    /// Assembly side: `top` or `bottom`.
    pub side: String,
    /// Image polarity: `positive` or `negative`.
    pub polarity: String,
}
impl ConformalCoatKeepout {
    fn plot_name_valid(name: &str) -> bool {
        let name = name.trim();
        !name.is_empty()
            && name.len() <= 48
            && name
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b'*' && b != b',')
    }
    /// True when every field is within its bound.
    pub fn valid(&self) -> bool {
        Self::plot_name_valid(&self.plot_name)
            && matches!(self.side.as_str(), "top" | "bottom")
            && matches!(self.polarity.as_str(), "positive" | "negative")
    }
    /// Side word for a Gerber FileFunction attribute.
    pub fn gerber_side(&self) -> &'static str {
        if self.side == "bottom" { "Bot" } else { "Top" }
    }
    /// Side words for human-readable export notes.
    pub fn side_label(&self) -> &'static str {
        if self.side == "bottom" {
            "bottom"
        } else {
            "top"
        }
    }
    /// Polarity word with an initial capital for Gerber attributes.
    pub fn gerber_polarity(&self) -> &'static str {
        if self.polarity == "negative" {
            "Negative"
        } else {
            "Positive"
        }
    }
}
/// Machining notes recorded for fabrication: whether the board edges are
/// plated and the tolerances the mill and drill are held to.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
pub struct MachiningNotes {
    /// True when board edges are plated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_plating: Option<bool>,
    /// Drill hole diameter tolerance in millimetres, plus or minus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill_tolerance: Option<f64>,
    /// Rout/edge dimension tolerance in millimetres, plus or minus.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge_tolerance: Option<f64>,
}
impl MachiningNotes {
    fn valid(&self) -> bool {
        self.drill_tolerance
            .is_none_or(|t| t.is_finite() && (0.0..=1.0).contains(&t))
            && self
                .edge_tolerance
                .is_none_or(|t| t.is_finite() && (0.0..=1.0).contains(&t))
    }
}
impl Default for Board {
    fn default() -> Self {
        Board {
            width: 60.0,
            height: 40.0,
            thickness: 1.6,
            clearance: 0.2,
            track_width: board_default_track_width(),
            rules: None,
            layer_connection: LayerConnection::default(),
            finish: board_finish(),
            er: board_er(),
            drill_origin: board_origin(),
            via_covering_default: ViaCovering::Open,
            layer_records: vec![],
            copper_layer_roles: vec![],
            via_spans: vec![],
            machining: None,
            pair_rules: vec![],
            diff_pairs: vec![],
            length_groups: vec![],
            rule_areas: vec![],
            user_layers: vec![],
            outline: None,
            outline_arcs: vec![],
            layer_shapes: BTreeMap::new(),
            footprints: vec![],
            tracks: vec![],
            vias: vec![],
            holes: vec![],
            datums: vec![],
            fiducials: vec![],
            netties: vec![],
            enclosure: None,
            zones: vec![],
            cutouts: vec![],
            texts: vec![],
            preserved: PreservedSource::default(),
            conformal_coat_keepout: Default::default(),
        }
    }
}
impl Board {
    /// The outline as a plain polygon with arcs cut into chords that stay
    /// within `max_chord_error` millimetres of the true edge; empty when the
    /// board has no traced outline.
    ///
    /// # Dependencies
    /// - crates/doc/src/outline.rs#flatten_outline
    ///
    /// # Do not
    /// - Do not use the vertex list directly in a reader: it draws arcs as chords.
    pub fn edge_ring(&self, max_chord_error: f64) -> Vec<Point> {
        match &self.outline {
            Some(points) => flatten_outline(points, &self.outline_arcs, max_chord_error),
            None => Vec::new(),
        }
    }
}
fn is_open_covering(c: &ViaCovering) -> bool {
    *c == ViaCovering::Open
}

/// Base64 attachment name for a SolidCraft enclosure stored on the project.
pub const ENCLOSURE_ATTACHMENT_NAME: &str = "enclosure.solidcraft";

fn default_enclosure_opacity() -> f64 {
    0.45
}

fn default_true() -> bool {
    true
}

/// A SolidCraft enclosure or assembly shown in the 3D view only.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BoardEnclosure {
    /// Embedded file name under [`Project::files`], usually [`ENCLOSURE_ATTACHMENT_NAME`].
    pub file: String,
    /// Path last imported from, for display only.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source_path: String,
    /// When true, the file carries a PCBCraft board export frame and needs no manual placement.
    #[serde(default)]
    pub auto_aligned: bool,
    #[serde(default)]
    pub offset: [f64; 3],
    #[serde(default = "default_one_scale")]
    pub scale: [f64; 3],
    #[serde(default)]
    pub rotate: [f64; 3],
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default = "default_enclosure_opacity")]
    pub opacity: f64,
    /// Row-major 4x4 placement of a referenced STEP body; identity when unset.
    #[serde(default = "enclosure_identity_transform")]
    pub transform: [f64; 16],
    /// Format of a body referenced by path instead of embedded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_format: Option<EnclosureSourceFormat>,
    /// Cached bounds of a referenced body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounds: Option<EnclosureBounds>,
    /// Optional mesh file drawn for the picture when the STEP holds curved faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_path: Option<String>,
    /// Board datums created when this enclosure was imported.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub linked_datums: Vec<Id>,
    /// Plain sentence when curved faces were skipped during import.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notice: Option<String>,
}

fn default_one_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}

impl BoardEnclosure {
    pub fn valid(&self) -> bool {
        (self.file == ENCLOSURE_ATTACHMENT_NAME
            || (self.file.is_empty() && !self.source_path.trim().is_empty()))
            && self.source_path.len() <= 1024
            && EnclosureRef::transform_valid(&self.transform)
            && self.bounds.as_ref().is_none_or(EnclosureBounds::valid)
            && self
                .mesh_path
                .as_ref()
                .is_none_or(|p| !p.trim().is_empty() && p.len() <= 1024)
            && self.offset.iter().all(|v| v.is_finite() && v.abs() <= 1e6)
            && self
                .rotate
                .iter()
                .all(|v| v.is_finite() && v.abs() <= 360.0)
            && self
                .scale
                .iter()
                .all(|v| v.is_finite() && *v > 0.0 && *v <= 100.0)
            && self.opacity.is_finite()
            && (0.0..=1.0).contains(&self.opacity)
    }
}

/// Physical board: outline, copper, holes and the rules that size them.
///
/// # Rules
/// - Width, height, thickness and clearance are finite and greater than zero.
/// - `width` and `height` cache the far corner of the outline extent.
///
/// # Dependencies
/// - crates/doc/src/layer_shape.rs#refresh_extent
/// - crates/doc/src/outline.rs
///
/// # Do not
/// - Write `width` or `height` except through `Board::refresh_extent`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Board {
    /// Derived from the outline and layer shapes (the far corner of the extent);
    /// never edit this. `Board::refresh_extent` is the only writer.
    pub width: f64,
    /// Derived from the outline and layer shapes (the far corner of the extent);
    /// never edit this. `Board::refresh_extent` is the only writer.
    pub height: f64,
    /// Board thickness in millimetres.
    pub thickness: f64,
    /// Default copper clearance in millimetres.
    pub clearance: f64,
    /// Default routed track width for nets in no class, in millimetres.
    #[serde(default = "board_default_track_width")]
    pub track_width: f64,
    /// Recorded fabrication minimums and preset metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<FabRules>,
    /// How vias join the two board sides (plated, rivet or soldered wire).
    #[serde(default, skip_serializing_if = "LayerConnection::is_empty")]
    pub layer_connection: LayerConnection,
    /// Surface finish applied to exposed copper, for example HASL or ENIG.
    #[serde(default = "board_finish")]
    pub finish: String,
    /// Relative permittivity of the substrate, used by impedance estimates.
    #[serde(default = "board_er")]
    pub er: f64,
    /// Origin that drill file coordinates are measured from, in millimetres.
    #[serde(default = "board_origin")]
    pub drill_origin: Point,
    /// Covering applied to every via that has no covering of its own.
    #[serde(default, skip_serializing_if = "is_open_covering")]
    pub via_covering_default: ViaCovering,
    /// Recorded per-layer fabrication notes in physical stack order (top to bottom).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layer_records: Vec<LayerRecord>,
    /// Design role per copper layer index (0 = top): signal, ground or power.
    #[serde(default, skip_serializing_if = "skip_copper_layer_roles")]
    pub copper_layer_roles: Vec<Option<String>>,
    /// Extra via spans (upper, lower copper layer index) the build allows
    /// beyond the generic ones, for example a buried span.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub via_spans: Vec<(u8, u8)>,
    /// Machining notes for fabrication, absent when none were recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machining: Option<MachiningNotes>,
    /// Drawn layer exported as the conformal coating keep-out Gerber, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conformal_coat_keepout: Option<ConformalCoatKeepout>,
    /// Clearance rules between specific pairs of nets, ordered by net ids.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pair_rules: Vec<NetPairRule>,
    /// Differential pairs: named net couples that route together with a
    /// coupling gap and, when set, matched lengths.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diff_pairs: Vec<DiffPair>,
    /// Length-match groups: nets whose routed lengths must agree within a
    /// tolerance.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub length_groups: Vec<LengthGroup>,
    /// Rectangular board areas that demand a stricter minimum copper
    /// separation for copper whose midpoints lie inside them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rule_areas: Vec<RuleArea>,
    /// Free-form closed board outline in millimetres, ordered around the
    /// perimeter and implicitly closed. This is the shape of the board and the
    /// default shape of every layer. Loading always fills it in (a rectangle for
    /// an old file); only a bare in-memory default has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Vec<Point>>,
    /// Arc midpoints for the outline, one entry per segment (vertex i to
    /// vertex i + 1, the last closing to vertex 0). `None` is a straight
    /// segment. Empty means the whole outline is straight.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outline_arcs: Vec<Option<Point>>,
    /// Own shapes of main (copper) layers, keyed by the position-based layer
    /// key (`F.Cu`, `In1.Cu`, `B.Cu`). A layer with no entry follows the board
    /// outline. Silkscreen, mask and paste follow their copper layer.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub layer_shapes: BTreeMap<String, LayerShape>,
    /// Footprints placed on the board, one per placed component.
    pub footprints: Vec<Footprint>,
    /// Copper tracks on the board.
    pub tracks: Vec<Track>,
    /// Plated through-hole vias joining front and back copper.
    #[serde(default)]
    pub vias: Vec<Via>,
    /// Optical assembly marks: bare copper circles the pick-and-place camera
    /// finds the board by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fiducials: Vec<Fiducial>,
    /// Net-tie pads: two touching round pads bridging exactly two nets,
    /// ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub netties: Vec<NetTie>,
    /// Unplated through holes drilled for mounting or clearance; they carry
    /// no copper and belong to no net.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<Hole>,
    /// Named mounting datums an enclosure tool can consume.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub datums: Vec<Datum>,
    /// SolidCraft enclosure or assembly for the 3D view; never in fabrication output.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enclosure: Option<BoardEnclosure>,
    /// Layers the designer draws for machines: cuts, perforations, custom
    /// silk and mask art, plotted alongside the copper.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user_layers: Vec<ArtLayer>,
    /// Poured copper zones, one polygon per zone on a single layer.
    #[serde(default)]
    pub zones: Vec<CopperZone>,
    /// Openings cut through the board, strictly inside the outline.
    pub cutouts: Vec<Cutout>,
    /// Text labels drawn on the board.
    #[serde(default)]
    pub texts: Vec<BoardText>,
    /// Source subtrees of an imported file this model has no field for, kept
    /// as text and written back on export. Empty for natively made objects.
    #[serde(default, skip_serializing_if = "PreservedSource::is_empty")]
    pub preserved: PreservedSource,
}
/// One extra bill-of-materials column defined by the project: which
/// component property to read and the header to print for it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct BomField {
    /// Component property key to read, for example "MPN".
    pub key: String,
    /// Column header to print; falls back to the key when empty.
    #[serde(default)]
    pub label: String,
}
impl BomField {
    fn valid(&self) -> bool {
        !self.key.trim().is_empty() && self.key.len() <= 64 && self.label.len() <= 64
    }
}
/// A text file attached to the project, for example a licence note or a
/// datasheet excerpt, stored verbatim so it travels with the design.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct EmbeddedFile {
    /// Attachment name, unique in the project, 1 to 128 characters.
    pub name: String,
    /// File body: plain text, or base64 when `encoding` is `base64`.
    pub data: String,
    /// `text` (the default) or `base64` for binary attachments such as PNG
    /// images, stored as standard base64 text.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub encoding: String,
}
/// Largest base64 text held for one binary attachment (about 2 MiB decoded).
pub const MAX_BINARY_ATTACHMENT_BASE64: usize = 2_796_204;
/// Binary attachments a project may carry.
pub const MAX_BINARY_ATTACHMENTS: usize = 8;
impl EmbeddedFile {
    /// True when the file holds base64 text for a binary payload.
    pub fn is_binary(&self) -> bool {
        self.encoding == "base64"
    }
    /// True when the name is set and the data fits the cap for its encoding.
    pub fn valid(&self) -> bool {
        let cap = match self.encoding.as_str() {
            "" | "text" => 262_144,
            "base64" => MAX_BINARY_ATTACHMENT_BASE64,
            _ => return false,
        };
        !self.name.trim().is_empty() && self.name.len() <= 128 && self.data.len() <= cap
    }
}
/// A picture shown under the schematic or the board for tracing. It points at
/// a base64 PNG attachment and never reaches any fabrication or image export.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ReferenceImage {
    pub id: Id,
    /// Name of the attached PNG file.
    pub file: String,
    /// `schematic` or `pcb`.
    pub view: String,
    /// Top-left corner of the picture, in millimetres; the picture extends
    /// right and down like the canvas does.
    pub x: f64,
    pub y: f64,
    /// Millimetres per image pixel.
    pub scale: f64,
    /// Paint opacity from 0 (invisible) to 1.
    pub opacity: f64,
    pub visible: bool,
}
impl ReferenceImage {
    fn valid(&self) -> bool {
        (self.view == "schematic" || self.view == "pcb")
            && !self.file.is_empty()
            && self.x.is_finite()
            && self.y.is_finite()
            && self.x.abs() <= 100_000.0
            && self.y.abs() <= 100_000.0
            && self.scale.is_finite()
            && (0.001..=100.0).contains(&self.scale)
            && self.opacity.is_finite()
            && (0.0..=1.0).contains(&self.opacity)
    }
}
/// A set of drawn graphics that translate together as one unit, so a
/// multi-graphic annotation can be repositioned in a single step.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct GraphicGroup {
    /// Stable id of this group.
    pub id: Id,
    /// Ids of the grouped graphics, two to 512 distinct members.
    pub graphics: Vec<Id>,
}
impl GraphicGroup {
    fn valid(&self) -> bool {
        self.graphics.len() >= 2 && self.graphics.len() <= 512 && {
            let unique: BTreeSet<Id> = self.graphics.iter().copied().collect();
            unique.len() == self.graphics.len()
        }
    }
}
/// A set of objects of any kind (parts, footprints, copper, text, graphics)
/// that move together, so a block of a design can be repositioned in one step.
///
/// # Rules
/// - Two to 512 distinct members; a member belongs to at most one object group.
/// - Ids that no longer name an object are dropped by `Project::prune_object_refs`.
///
/// # Dependencies
/// - crates/engine/src/lib.rs#object.group
///
/// # Do not
/// - Store the same id in two object groups.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ObjectGroup {
    /// Stable id of the group.
    pub id: Id,
    /// Ids of the grouped objects, in the order they were grouped.
    pub members: Vec<Id>,
}
impl ObjectGroup {
    fn valid(&self) -> bool {
        self.members.len() >= 2 && self.members.len() <= 512 && {
            let unique: BTreeSet<Id> = self.members.iter().copied().collect();
            unique.len() == self.members.len()
        }
    }
}
/// An assembly variant of the design: a named alternate build in which a
/// chosen set of components is marked do not populate.
///
/// # Rules
/// - Each `omitted_parts` record must pass `OmittedPartRecord::valid`.
/// - Keys are checked against components when the project validates.
/// - `Project::prune_variant_component_refs` drops stale or dangling entries.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Variant {
    /// Variant name, unique within the project.
    pub name: String,
    /// Optional note describing what this variant changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Ids of components this variant leaves unpopulated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dnp: Vec<Id>,
    /// Why each unpopulated part is left off and what to try instead.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub omitted_parts: BTreeMap<Id, pcbcraft_library::OmittedPartRecord>,
    /// Components this variant populates with a different package, ordered by
    /// component id. A variant bill of materials skips unpopulated parts and
    /// prints these swaps in place of the footprints the design places.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub footprints: Vec<FootprintOverride>,
}
impl Variant {
    /// True when this build leaves the component unpopulated (variant list or part property).
    pub fn leaves_component_off(&self, component: &Component) -> bool {
        self.dnp.contains(&component.id) || component.field_marks_left_off()
    }
    fn valid(&self) -> bool {
        !self.name.trim().is_empty()
            && self.name.len() <= 64
            && self.note.as_ref().is_none_or(|n| n.len() <= 256)
            && self.dnp.len() <= 2048
            && self.omitted_parts.len() <= 2048
            && self
                .omitted_parts
                .iter()
                .all(|(id, rec)| *id != 0 && rec.valid())
            && self.footprints.len() <= 512
            && self.footprints.iter().all(|o| {
                !o.footprint.trim().is_empty() && o.footprint.len() <= 128 && o.component != 0
            })
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static PRUNE_VARIANT_LIVE_LOOKUP_BUILDS: std::cell::Cell<usize> =
        const { std::cell::Cell::new(0) };
}

/// Map each live component id to its record for variant reference pruning.
fn live_component_lookup(components: &[Component]) -> BTreeMap<Id, &Component> {
    #[cfg(test)]
    PRUNE_VARIANT_LIVE_LOOKUP_BUILDS.with(|c| c.set(c.get() + 1));
    components.iter().map(|c| (c.id, c)).collect()
}

/// Prune DNP lists, footprint swaps and omitted-part notes on `variants` using
/// `live_components` only (no component list scan).
fn prune_variants_live_component_refs(
    variants: &mut [Variant],
    live_components: &BTreeMap<Id, &Component>,
) {
    for variant in variants {
        variant.dnp.retain(|id| live_components.contains_key(id));
        variant
            .footprints
            .retain(|row| live_components.contains_key(&row.component));
        let drop_note: Vec<Id> = variant
            .omitted_parts
            .keys()
            .filter(|id| {
                live_components
                    .get(id)
                    .is_none_or(|c| !variant.leaves_component_off(c))
            })
            .copied()
            .collect();
        for id in drop_note {
            variant.omitted_parts.remove(&id);
        }
    }
}

/// One component's package swap inside an assembly variant: this build
/// populates that component position with the named footprint instead of the
/// one the design places.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FootprintOverride {
    /// Component whose package this variant swaps.
    pub component: Id,
    /// Footprint name this variant populates, 1 to 128 characters.
    pub footprint: String,
}
fn default_project_unit() -> String {
    "mm".into()
}
/// One named, reusable pad cross-section: the shape, size and optional drill
/// a footprint pad takes on when the stack is applied to it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Padstack {
    /// Name used by commands to pick this stack.
    pub name: String,
    /// Copper shape: "circle", "rect", "oval" or "roundrect".
    pub shape: String,
    /// Copper extent in millimetres, x by y.
    pub size: Point,
    /// Drill diameter in millimetres; absent means an un-drilled surface pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
    /// Corner rounding ratio for roundrect copper, 0 to 0.5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roundrect_ratio: Option<f64>,
}
/// One row of the project library table: a nickname mapped to a folder of
/// library files, so a command can address a file by nickname.
///
/// # Rules
/// - At most 64 rows. Nicknames are unique, 1 to 64 characters, with no slash.
/// - A path is 1 to 1024 characters.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LibraryLink {
    /// Nickname used as the first path segment by library commands.
    pub name: String,
    /// Folder that holds the library files for this nickname.
    pub path: String,
}
/// V-score cut lines across the panel when separation is V-score; empty for tab routing.
pub fn panel_score_lines(project: &Project) -> Result<Vec<(Point, Point)>, String> {
    let settings = &project.panel;
    if !settings.enabled {
        return Err("panel checks need enabled panel settings".into());
    }
    if settings.separation != PanelSeparation::VScore {
        return Ok(Vec::new());
    }
    let layout = panel_layout(project)?;
    let mut lines = Vec::new();
    for column in 0..layout.columns.saturating_sub(1) {
        let x = layout.rail
            + (column + 1) as f64 * layout.board_width
            + column as f64 * layout.pitch_x
            + layout.pitch_x / 2.0;
        lines.push((Point::new(x, 0.0), Point::new(x, layout.panel_height)));
    }
    for row in 0..layout.rows.saturating_sub(1) {
        let y = layout.rail
            + (row + 1) as f64 * layout.board_height
            + row as f64 * layout.pitch_y
            + layout.pitch_y / 2.0;
        lines.push((Point::new(0.0, y), Point::new(layout.panel_width, y)));
    }
    Ok(lines)
}
/// V-score or breakaway score segments on the board profile: panel score
/// lines when the design is panelized with V-score, plus drawn cut figures
/// on user layers.
pub fn board_vscore_segments(project: &Project) -> Vec<(Point, Point)> {
    let mut lines = Vec::new();
    if project.panel.enabled
        && project.panel.separation == PanelSeparation::VScore
        && let Ok(panel) = panel_score_lines(project)
    {
        lines.extend(panel);
    }
    for layer in &project.board.user_layers {
        if layer.kind != ArtKind::Cut {
            continue;
        }
        for shape in &layer.shapes {
            for path in shape.paths() {
                for edge in path.points.windows(2) {
                    lines.push((edge[0], edge[1]));
                }
            }
        }
    }
    lines
}
/// Tab-routing cut paths between copies when tab separation is active.
pub fn panel_tab_segments(project: &Project) -> Result<Vec<(Point, Point)>, String> {
    let settings = &project.panel;
    if !settings.enabled {
        return Err("panel checks need enabled panel settings".into());
    }
    if settings.separation != PanelSeparation::Tab {
        return Ok(Vec::new());
    }
    let layout = panel_layout(project)?;
    let mut segments = Vec::new();
    for column in 0..layout.columns.saturating_sub(1) {
        let x = layout.rail
            + (column + 1) as f64 * layout.board_width
            + column as f64 * layout.pitch_x
            + layout.pitch_x / 2.0;
        segments.push((
            Point::new(x, layout.rail),
            Point::new(x, layout.panel_height - layout.rail),
        ));
    }
    for row in 0..layout.rows.saturating_sub(1) {
        let y = layout.rail
            + (row + 1) as f64 * layout.board_height
            + row as f64 * layout.pitch_y
            + layout.pitch_y / 2.0;
        segments.push((
            Point::new(layout.rail, y),
            Point::new(layout.panel_width - layout.rail, y),
        ));
    }
    Ok(segments)
}
/// Tab-routing channel width in millimetres when tab separation is active.
pub fn panel_tab_channel_width(project: &Project) -> Option<f64> {
    let settings = &project.panel;
    if settings.enabled && settings.separation == PanelSeparation::Tab {
        Some(settings.tab_channel)
    } else {
        None
    }
}
/// Default assembler panel limit until a fabrication profile supplies shop values.
pub const PANEL_ASSEMBLER_MAX_MM: f64 = 250.0;
/// Minimum copper clearance from a V-score line (standards default).
pub const PANEL_SCORE_COPPER_MIN_MM: f64 = 0.40;
/// Minimum component body clearance from a V-score line (standards default).
pub const PANEL_SCORE_COMPONENT_MIN_MM: f64 = 1.0;
/// Minimum routed tab channel width (standards default).
pub const PANEL_TAB_CHANNEL_MIN_MM: f64 = 1.6;
/// Panel fiducial count expected in the rails.
pub const PANEL_FIDUCIAL_COUNT: usize = 3;
/// Most named numeric parameters one project may carry.
pub const MAX_PARAMETERS: usize = 128;
/// Largest absolute parameter value a project records, in millimetres.
pub const MAX_PARAMETER_VALUE: f64 = 10_000.0;
/// Longest parameter note a project records, in bytes.
pub const MAX_PARAMETER_NOTE: usize = 256;
/// Most object fields one project may bind to a parameter.
pub const MAX_BINDINGS: usize = 1024;
/// A named numeric value that commands reference by name instead of
/// retyping a number, so one edit moves everything that depends on it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    /// The number every reference to this name resolves to, in millimetres.
    pub value: f64,
    /// Free-form reminder of what the number means, carried with the design.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}
/// One numeric field of one object recorded as following a named parameter:
/// setting the parameter writes this field again and re-runs its range checks.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    /// The object whose field follows the parameter.
    pub object: Id,
    /// The field that follows it; a closed set, one variant per numeric
    /// field a command accepts a parameter name for.
    pub field: Field,
    /// The parameter the field follows.
    pub parameter: String,
}
/// The closed set of numeric object fields a named parameter can drive.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    /// Drill diameter, or slot width, of an unplated hole.
    HoleDiameter,
    /// X coordinate of an unplated hole's near centre.
    HoleX,
    /// Y coordinate of an unplated hole's near centre.
    HoleY,
    /// Outer copper pad diameter of a plated via.
    ViaDiameter,
    /// Drilled diameter of a plated via.
    ViaDrill,
    /// X coordinate of a plated via's centre.
    ViaX,
    /// Y coordinate of a plated via's centre.
    ViaY,
}
impl Field {
    /// True when this field belongs to an unplated hole.
    pub fn is_hole(&self) -> bool {
        matches!(self, Field::HoleDiameter | Field::HoleX | Field::HoleY)
    }
    /// True when this field belongs to a plated via.
    pub fn is_via(&self) -> bool {
        matches!(
            self,
            Field::ViaDiameter | Field::ViaDrill | Field::ViaX | Field::ViaY
        )
    }
}
/// True when `name` is a usable parameter name: one to 32 bytes starting with
/// a letter or underscore, then letters, digits or underscores.
pub fn valid_parameter_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 32
        && name
            .bytes()
            .next()
            .is_some_and(|b| b.is_ascii_alphabetic() || b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}
/// True when `note` fits the parameter note limit.
pub fn valid_parameter_note(note: &str) -> bool {
    note.len() <= MAX_PARAMETER_NOTE
}
/// True when `value` is a finite number a parameter may hold.
pub fn valid_parameter_value(value: f64) -> bool {
    value.is_finite() && value.abs() <= MAX_PARAMETER_VALUE
}
/// Settings for the `missing_decoupling` check: capacitor proximity and suggested value.
///
/// # Rules
/// - `max_distance_mm` is the shortest same-net copper path from IC power pad to capacitor pad in mm.
/// - At the 2.0 mm default, `DecouplingRule::distance_for_value` picks 2.0 mm (100 nF), 5.0 mm (1 uF), or 20.0 mm (bulk).
/// - `class_max_mm` loosens or tightens the limit for the power nets of one net class.
/// - Default values (2.0 mm, "100 nF", no class limits) are omitted from saved files until changed.
///
/// # Dependencies
/// - crates/rules/src/decoupling.rs (reads the rule)
/// - crates/engine/src/lib.rs
/// - `rules.decoupling_set`
///
/// # Do not
/// - Store per-part overrides here; part rules belong on the component rule record.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct DecouplingRule {
    /// Largest allowed pad to pad distance in millimetres.
    pub max_distance_mm: f64,
    /// Capacitor value the finding suggests, as plain text.
    pub suggested_value: String,
    /// Copper path limit in millimetres by net class id. It applies to power
    /// nets in that class and wins over `max_distance_mm` and the value tiers.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub class_max_mm: BTreeMap<Id, f64>,
}
/// Project limit the `missing_decoupling` check falls back to, in millimetres.
const DEFAULT_DECOUPLING_DISTANCE_MM: f64 = 2.0;
/// Most net classes that may carry their own decoupling limit.
const MAX_DECOUPLING_CLASS_LIMITS: usize = 256;

impl Default for DecouplingRule {
    fn default() -> Self {
        Self {
            max_distance_mm: DEFAULT_DECOUPLING_DISTANCE_MM,
            suggested_value: "100 nF".into(),
            class_max_mm: BTreeMap::new(),
        }
    }
}

impl DecouplingRule {
    /// True when nothing was changed from the defaults.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Refuse a distance outside 0.1 to 50 mm or a value that is empty or long.
    pub fn validate(&self) -> Result<(), String> {
        let in_range = |mm: &f64| mm.is_finite() && (0.1..=50.0).contains(mm);
        if !in_range(&self.max_distance_mm) || !self.class_max_mm.values().all(in_range) {
            return Err("decoupling distance must be between 0.1 and 50 mm".into());
        }
        if self.class_max_mm.len() > MAX_DECOUPLING_CLASS_LIMITS {
            return Err("too many net classes carry a decoupling distance".into());
        }
        let value = self.suggested_value.trim();
        if value.is_empty() || value.len() > 32 {
            return Err("decoupling value must be 1 to 32 characters".into());
        }
        Ok(())
    }

    /// Copper path limit in millimetres for a capacitor whose value text is
    /// `value`: 2.0 mm for a small local capacitor such as 100 n, 5.0 mm for a
    /// 1 u rail capacitor and 20.0 mm for bulk. The numbers are engineering
    /// defaults for the two codes this rule feeds, so they stay visible here.
    ///
    /// # Rules
    /// - A project limit other than the 2.0 mm default wins outright: a person
    ///   who sets a number means it for every capacitor on the board.
    /// - A value text with no readable number plus a p, n or u unit falls back
    ///   to `self.max_distance_mm` rather than guessing a tier.
    /// - Never return a non-finite limit.
    ///
    /// # Dependencies
    /// - crates/rules/src/decoupling.rs calls this for the nearest capacitor on
    ///   each power net before it reports `decoupling_distance`.
    ///
    /// # Do not
    /// - Read a per-net-class limit here; `limit_for` does that.
    pub fn distance_for_value(&self, value: &str) -> f64 {
        if self.max_distance_mm != DEFAULT_DECOUPLING_DISTANCE_MM {
            return self.max_distance_mm;
        }
        match farad_value(value) {
            Some(farads) if farads < 5.0e-7 => 2.0,
            Some(farads) if farads < 1.0e-5 => 5.0,
            Some(_) => 20.0,
            None => self.max_distance_mm,
        }
    }

    /// Copper path limit in millimetres for a capacitor of `value` on a power
    /// net of net class `class`: the class limit when one is set, else
    /// `distance_for_value`.
    pub fn limit_for(&self, class: Option<Id>, value: &str) -> f64 {
        class
            .and_then(|id| self.class_max_mm.get(&id).copied())
            .unwrap_or_else(|| self.distance_for_value(value))
    }
}

/// Farads a capacitor value text stands for, as in `100n`, `100nF`, `1u`,
/// `4.7µF` or `22 uF/25V`: the leading number times the first p, n or u unit
/// found after it. Nothing else parses, so an unknown text yields `None`.
fn farad_value(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.len() > 64 {
        return None;
    }
    let digits_end = trimmed.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
    let number: f64 = trimmed[..digits_end].parse().ok()?;
    let unit = trimmed[digits_end..].to_ascii_lowercase();
    let scale = if unit.contains('p') {
        1.0e-12
    } else if unit.contains('n') {
        1.0e-9
    } else if unit.contains('u') || unit.contains('µ') || unit.contains('μ') {
        1.0e-6
    } else {
        return None;
    };
    (number > 0.0 && number < 1.0e9).then_some(number * scale)
}
/// One saved design: schematic, board, library and project settings.
///
/// # Rules
/// - `format` is `pcbcraft` and `version` is 1 through [`FORMAT_VERSION`].
/// - `name` is 1 to 256 bytes. Stored coordinates stay millimetres.
/// - Object ids are unique and non-zero.
///
/// # Dependencies
/// - crates/library/src/lib.rs
/// - crates/doc/src/layer_names.rs
///
/// # Do not
/// - Treat `unit` as a change to stored coordinates; they stay millimetres.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(remote = "Self")]
pub struct Project {
    /// File format marker; must be `pcbcraft`.
    pub format: String,
    /// Format version this file uses, 1 through [`FORMAT_VERSION`].
    pub version: u32,
    /// File marker: copper layers are named by stackup (see [`LayerNaming`]).
    #[serde(default, skip_deserializing)]
    pub layer_naming: LayerNaming,
    /// Project display name, 1 to 256 bytes.
    pub name: String,
    /// The unit this design is read in: "mm", "mil" or "inch". Stored
    /// coordinates stay millimetres; inch fabrication output is converted,
    /// while mil is a reading and reporting convention.
    #[serde(default = "default_project_unit")]
    pub unit: String,
    /// Schematic components in the design.
    pub components: Vec<Component>,
    /// Named electrical nets.
    pub nets: Vec<Net>,
    /// Named net classes carrying clearance and default width rules.
    #[serde(default)]
    pub net_classes: Vec<NetClass>,
    /// Clearance overrides between net classes, stricter than either class alone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub class_pairs: Vec<ClassPairRule>,
    /// Named schematic pages, ordered by id; sheet 0 is the implicit root.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<Sheet>,
    /// Display name for schematic page 0 when the designer sets one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_sheet_name: Option<String>,
    /// Per-page title block fields and drawing defaults; a page without a
    /// record uses [`PageSettings::new`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page_settings: Vec<PageSettings>,
    /// Named hierarchy ports, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ports: Vec<Port>,
    /// The page each drawn wire and label was drawn on, by object id. An
    /// object with no entry shows on the page of the nearest pin of its net.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub schematic_pages: std::collections::BTreeMap<Id, Id>,
    /// Placed copies of template schematic pages, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheet_instances: Vec<SheetInstance>,
    /// Extra bill-of-materials columns, in print order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bom_fields: Vec<BomField>,
    /// Manufacturer names and aliases for compliance matching.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub manufacturers: Vec<ManufacturerRecord>,
    /// Compliance rule sets, role and target markets for this design.
    #[serde(default, skip_serializing_if = "ComplianceProjectSettings::is_empty")]
    pub compliance_settings: ComplianceProjectSettings,
    /// Compliance findings the designer muted with a stored reason.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub compliance_mutes: Vec<ComplianceFindingMute>,
    /// Export-and-trade rule set: ITAR reminder flag and tariff exposure table.
    #[serde(default, skip_serializing_if = "ExportTradeSettings::is_empty")]
    pub export_trade: ExportTradeSettings,
    /// Optional drawing frame and title-block template for plots and PDFs.
    #[serde(default)]
    pub drawing_frame: DrawingFrame,
    /// Text files attached to the project, ordered by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<EmbeddedFile>,
    /// Reference pictures under the canvases, ordered by id; editor-only.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_images: Vec<ReferenceImage>,
    /// Assembly variants, ordered by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<Variant>,
    /// Groups of drawn graphics that translate together, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphic_groups: Vec<GraphicGroup>,
    /// Groups of objects of any kind that move together, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub object_groups: Vec<ObjectGroup>,
    /// Ids of locked objects other than footprints (a footprint stores its own
    /// lock in `Footprint::locked`); locked objects refuse moves.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub locked_objects: Vec<Id>,
    /// Named fabrication output recipes, ordered by name, re-runnable after
    /// any edit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub output_jobs: Vec<OutputJob>,
    /// Regenerable fabrication outputs, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artifacts: Vec<Artifact>,
    /// Export packages this project saves besides the bundled ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packages: Vec<PackageDef>,
    /// What each package export last wrote, by package id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub package_runs: Vec<PackageRun>,
    /// Manufacturing panel grid; disabled until the designer enables it.
    #[serde(default)]
    pub panel: PanelSettings,
    /// Checks the designer wrote themselves, in the order they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub custom_checks: Vec<CustomCheck>,
    /// Assumed values and choices with their source, one record per object and field.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub assumptions: Vec<AssumptionRecord>,
    /// How to recover each programmable part after a failed firmware update.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programming_recovery: Vec<ProgrammingRecoveryNote>,
    /// Virtual probes on nets or pins, read from the DC simulation, ordered by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub probes: Vec<Probe>,
    /// Pin-type connection matrix overrides keyed `"<type_a>|<type_b>"` with
    /// sorted types; values are `"ok"`, `"warning"` or `"error"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pin_matrix: BTreeMap<String, String>,
    /// References of parts whose pads moved when an older design was brought to
    /// format 3, so their routes need another look.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reroute_parts: Vec<String>,
    /// Free-form project metadata such as title, revision, company or notes,
    /// keyed by lower-case name and carried with the saved design.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub meta: BTreeMap<String, String>,
    /// Settings read by the `missing_decoupling` check; the defaults apply
    /// until the designer changes them.
    #[serde(default, skip_serializing_if = "DecouplingRule::is_default")]
    pub decoupling: DecouplingRule,
    /// Differential pair and bit rate chosen for the Eye diagram page.
    #[serde(default, skip_serializing_if = "EyeDiagramSettings::is_empty")]
    pub eye_diagram: EyeDiagramSettings,
    /// Named numeric values commands may reference by name instead of
    /// retyping a number, keyed by name and carried with the saved design.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub parameters: BTreeMap<String, Parameter>,
    /// Object fields that follow a named parameter, so changing the parameter
    /// moves everything that depends on it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bindings: Vec<Binding>,
    /// Named distance constraints between board holes and vias.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    /// Maximum board distance from a connector signal pad to a protection
    /// device pad on the same net.
    #[serde(
        default = "default_esd_max_distance_mm",
        skip_serializing_if = "is_default_esd_max_mm"
    )]
    pub esd_max_distance_mm: f64,
    /// How close a ground stitching via must sit to a layer change on a fast
    /// net, in millimetres, for the `return_path` check. The default of 2 mm
    /// stays out of the saved file until it is changed.
    #[serde(
        default = "default_stitch_distance_mm",
        skip_serializing_if = "is_default_stitch_mm"
    )]
    pub stitch_distance_mm: f64,
    /// How close a ground pad or via must sit to a test point for the
    /// `testpoint_ground` check, in millimetres. The default of 2 mm stays out of the saved file
    /// until it is changed.
    #[serde(
        default = "default_testpoint_ground_distance_mm",
        skip_serializing_if = "is_default_testpoint_ground_mm"
    )]
    pub testpoint_ground_distance_mm: f64,
    /// How many trace widths apart (edge to edge) two parallel tracks must be for the
    /// `parallel_crosstalk` check to leave them alone, 1 to 10. The default of 3 stays out of
    /// the saved file until it is changed.
    #[serde(
        default = "default_crosstalk_gap_widths",
        skip_serializing_if = "is_default_crosstalk_gap_widths"
    )]
    pub crosstalk_gap_widths: f64,
    /// The share of the rise-time edge length above which a side by side run or a routed net
    /// counts as long, 0.05 to 1. The default of one sixth stays out of the saved file.
    #[serde(
        default = "default_crosstalk_edge_fraction",
        skip_serializing_if = "is_default_crosstalk_edge_fraction"
    )]
    pub crosstalk_edge_fraction: f64,
    /// Per-check-code severity overrides: "error", "warning" or "off" to
    /// silence a check whose findings this design accepts as normal.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rule_severity: BTreeMap<String, String>,
    /// Per-check-code object exclusions: a finding for one of these codes is
    /// dropped when every object it names is on that code's exclusion list.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rule_exclusions: BTreeMap<String, Vec<Id>>,
    /// Per-check-code rectangular areas: a finding for one of these codes is
    /// dropped when every object it names sits inside one of its rectangles.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rule_regions: BTreeMap<String, Vec<RuleRegion>>,
    /// Companion-part intent rules, from profiles or edited on the project.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub companion_rules: Vec<CompanionRule>,
    /// Links placed schematic components to generic and orderable library records.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part_links: BTreeMap<Id, PlacedPartLink>,
    /// Named library folders that library commands resolve through: a path
    /// whose first segment matches a nickname is rewritten to the mapped
    /// folder, so the design opens on another machine without retyping it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library_table: Vec<LibraryLink>,
    /// Named reusable pad shapes that footprint pads can adopt, so one
    /// fabrication decision (a part's copper and drill) is defined once and
    /// applied to many pads instead of retyped per footprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub padstacks: Vec<Padstack>,
    /// Shop machine profiles copied from presets or imported from TOML.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub machine_profiles: Vec<MachineProfile>,
    /// Logical pin-to-pin wires.
    pub wires: Vec<Wire>,
    /// Free-form schematic wires with explicit vertices.
    #[serde(default)]
    pub drawn_wires: Vec<DrawnWire>,
    /// Free-standing drawing primitives for schematic and board graphics.
    #[serde(default)]
    pub graphics: Vec<Graphic>,
    /// Named net annotations placed on the schematic.
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Pins explicitly marked unconnected.
    #[serde(default)]
    pub no_connects: Vec<NoConnectFlag>,
    /// Physical board of this design.
    pub board: Board,
    /// Symbols, footprints and parts embedded in this design.
    #[serde(default)]
    pub library: ProjectLibrary,
    /// When true, schematic edits that change parts, footprints or nets
    /// reconcile the board in the same undo step as the edit.
    #[serde(default = "default_auto_sync")]
    pub auto_sync: bool,
    /// True when the board came from an imported file with no schematic behind
    /// it. Sync from the schematic is then off, because there is nothing to
    /// sync from and it would reset the imported pads.
    #[serde(default, skip_serializing_if = "is_false")]
    pub board_only: bool,
    /// Last collaboration relay sequence number applied to this project.  
    /// Written only while inside a collaborative room; used for late-joiner
    /// resync from the relay log.
    #[serde(default, skip_serializing_if = "is_none")]
    pub collab_seq: Option<u64>,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn is_none<T>(v: &Option<T>) -> bool {
    v.is_none()
}

fn default_auto_sync() -> bool {
    true
}

fn default_esd_max_distance_mm() -> f64 {
    10.0
}

fn is_default_esd_max_mm(v: &f64) -> bool {
    v.is_finite() && (*v - default_esd_max_distance_mm()).abs() < 1e-9
}

fn default_stitch_distance_mm() -> f64 {
    2.0
}

fn is_default_stitch_mm(v: &f64) -> bool {
    v.is_finite() && (*v - default_stitch_distance_mm()).abs() < 1e-9
}

fn default_testpoint_ground_distance_mm() -> f64 {
    2.0
}

fn is_default_testpoint_ground_mm(v: &f64) -> bool {
    v.is_finite() && (*v - default_testpoint_ground_distance_mm()).abs() < 1e-9
}

fn default_crosstalk_gap_widths() -> f64 {
    3.0
}

fn is_default_crosstalk_gap_widths(v: &f64) -> bool {
    v.is_finite() && (*v - default_crosstalk_gap_widths()).abs() < 1e-9
}

fn default_crosstalk_edge_fraction() -> f64 {
    1.0 / 6.0
}

fn is_default_crosstalk_edge_fraction(v: &f64) -> bool {
    v.is_finite() && (*v - default_crosstalk_edge_fraction()).abs() < 1e-9
}
/// Which library records a placed component uses.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedPartLink {
    pub component_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub orderable_part_id: Option<String>,
}
/// Library records copied into this project so the design stays self contained.
///
/// # Rules
/// - Size and uniqueness limits live on [`ProjectLibrary::validate`].
///
/// # Dependencies
/// - crates/library/src/lib.rs
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ProjectLibrary {
    /// Provenance notices stored with the embedded library.
    #[serde(default)]
    pub notices: Vec<String>,
    /// Symbol definitions embedded in the project.
    pub symbols: Vec<pcbcraft_library::SymbolDefinition>,
    /// Footprint definitions embedded in the project.
    pub footprints: Vec<pcbcraft_library::FootprintDefinition>,
    /// Catalogue parts embedded in the project.
    #[serde(default)]
    pub parts: Vec<pcbcraft_library::Part>,
    /// Parameters, alternates and provenance for project-library parts that
    /// do not fit in the symbol or footprint files, one record per symbol.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_sidecars: Vec<pcbcraft_library::PartSidecar>,
    /// Interface rule profiles embedded in this design, overriding built-ins by id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interface_profiles: Vec<InterfaceProfileEntry>,
    /// Generic part definitions copied into the project (symbol, footprint, parameters).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub part_components: Vec<pcbcraft_library::records::ComponentRecord>,
    /// Orderable manufacturer parts bound to a [`part_components`] entry.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orderable_parts: Vec<pcbcraft_library::records::OrderablePartRecord>,
    /// Second sources and alternates keyed by project-library symbol name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part_substitutes: BTreeMap<String, pcbcraft_library::PartSubstitutes>,
    /// Edited symbol pin to footprint pad maps, keyed by project-library symbol name. A part
    /// with no entry uses the map made by matching pin numbers to pad numbers.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub part_pin_maps: BTreeMap<String, pcbcraft_library::PinPadMap>,
    /// When true, model transforms for library footprints are editable in the project
    /// even if the footprint is not in the project's own library.
    #[serde(default, skip_serializing_if = "is_false")]
    pub allow_library_footprint_edits: bool,
}
impl ProjectLibrary {
    /// Checks the project's embedded library against its size and uniqueness limits.
    ///
    /// # Rules
    /// - At most 256 symbols, 256 footprints, 256 parts, 256 notices and 64 interface profiles.
    /// - Each notice is at most 128 KiB. Symbol names, footprint names, part ids and part MPNs are unique.
    /// - Sidecars validate and reject duplicate names. Substitutes and pin maps name symbols that exist.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs
    /// - crates/library/src/records.rs
    /// - crates/library/src/part_types.rs
    pub fn validate(&self) -> Result<(), String> {
        if self.notices.len() > 256 || self.notices.iter().any(|s| s.len() > 128 * 1024) {
            return Err("library provenance notice limit exceeded".into());
        }
        if self.symbols.len() > 256 || self.footprints.len() > 256 {
            return Err("project library supports at most 256 symbols and 256 footprints".into());
        }
        if self.parts.len() > pcbcraft_library::MAX_PARTS {
            return Err("project library supports at most 256 parts".into());
        }
        pcbcraft_library::records::validate_store(&self.part_components, &self.orderable_parts)?;
        if self.interface_profiles.len() > 64 {
            return Err("project library supports at most 64 interface profiles".into());
        }
        let mut profile_ids = BTreeSet::new();
        for entry in &self.interface_profiles {
            entry.validate()?;
            if !profile_ids.insert(&entry.id) {
                return Err("duplicate interface profile id in project library".into());
            }
        }
        if self.part_sidecars.len() > 256 {
            return Err("project library supports at most 256 part records".into());
        }
        let mut sidecar_symbols = BTreeSet::new();
        for record in &self.part_sidecars {
            record.validate()?;
            if !sidecar_symbols.insert(&record.symbol) {
                return Err("duplicate library part symbol name".into());
            }
        }
        if self.part_substitutes.len() > 256 {
            return Err("part substitute records exceed the library symbol limit".into());
        }
        for (name, subs) in &self.part_substitutes {
            if name.is_empty() || name.len() > 128 {
                return Err("part substitute keys must be 1 to 128 bytes".into());
            }
            if !self.symbols.iter().any(|s| s.name == *name) {
                return Err(format!(
                    "no library symbol named {name} for substitute record"
                ));
            }
            subs.validate()?;
            for alt in &subs.alternates {
                if alt.symbol == *name {
                    return Err("a part cannot list itself as an alternate".into());
                }
                if !self.symbols.iter().any(|s| s.name == alt.symbol) {
                    return Err(format!("no library symbol named {}", alt.symbol));
                }
                if !alt.footprint.is_empty()
                    && !self.footprints.iter().any(|f| f.name == alt.footprint)
                {
                    return Err(format!("no library footprint named {}", alt.footprint));
                }
            }
        }
        if self.part_pin_maps.len() > 256 {
            return Err("pin to pad maps exceed the library symbol limit".into());
        }
        for (name, map) in &self.part_pin_maps {
            if !self.symbols.iter().any(|s| s.name == *name) {
                return Err(format!(
                    "no library symbol named {name} for its pin to pad map"
                ));
            }
            if map.rows.len() > 4096 || map.pad_roles.len() > 4096 {
                return Err("a pin to pad map is too large".into());
            }
        }
        let mut names = BTreeSet::new();
        for s in &self.symbols {
            s.validate().map_err(|e| e.to_string())?;
            if !names.insert(&s.name) {
                return Err("duplicate library symbol name".into());
            }
        }
        names.clear();
        for f in &self.footprints {
            f.validate().map_err(|e| e.to_string())?;
            if !names.insert(&f.name) {
                return Err("duplicate library footprint name".into());
            }
        }
        names.clear();
        let mut ids = BTreeSet::new();
        for part in &self.parts {
            part.validate().map_err(|e| e.to_string())?;
            if !ids.insert(part.id) {
                return Err("duplicate library part id".into());
            }
            if !names.insert(&part.mpn) {
                return Err("duplicate library part MPN".into());
            }
        }
        Ok(())
    }
}
/// A closed polygon outline: 3-256 distinct vertices, the first repeated last,
/// finite in-range coordinates and nonzero enclosed area.
/// Signed area in square millimetres of an implicitly closed polygon, by the
/// shoelace formula: positive when the vertices wind counter-clockwise, zero
/// for polygons with fewer than three vertices.
pub fn outline_signed_area(points: &[Point]) -> f64 {
    if points.len() < 3 {
        return 0.0;
    }
    let mut area = 0.0;
    for (i, a) in points.iter().enumerate() {
        let b = points[(i + 1) % points.len()];
        area += a.x * b.y - b.x * a.y;
    }
    area / 2.0
}
/// Area in square millimetres of an implicitly closed polygon, by the
/// shoelace formula; zero for polygons with fewer than three vertices.
pub fn outline_area(points: &[Point]) -> f64 {
    outline_signed_area(points).abs()
}

/// Checks a zone outline: closed, 3 to 256 vertices, in range, nonzero area.
///
/// # Rules
/// - The first vertex is repeated last, so the point count is 4 to 257.
/// - Every vertex passes [`Point::valid`]. Absolute shoelace area is at least 1e-6.
///
/// # Dependencies
/// - crates/geom/src/lib.rs
pub fn validate_closed_outline(outline: &[Point]) -> Result<(), String> {
    if outline.len() < 4 || outline.len() > 257 {
        return Err("a zone outline needs 3 to 256 vertices".into());
    }
    if outline.first() != outline.last() {
        return Err("zone outline must be closed".into());
    }
    if !outline.iter().all(|pt| pt.valid()) {
        return Err("zone outline vertex is out of range".into());
    }
    let mut area = 0.0;
    for edge in outline.windows(2) {
        area += edge[0].x * edge[1].y - edge[1].x * edge[0].y;
    }
    if area.abs() < 1e-6 {
        return Err("zone outline has no area".into());
    }
    Ok(())
}
/// Writes the project with copper layers named by its own stackup.
///
/// # Rules
/// - The context lasts for this call only; see [`layer_names::Scope`].
///
/// # Dependencies
/// - crates/doc/src/layer_names.rs#Scope
impl Serialize for Project {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let _scope = layer_names::Scope::enter(self.copper_layer_count());
        Project::serialize(self, serializer)
    }
}

/// Reads the project, naming copper layers by its stackup when the file
/// carries the `layer_naming` marker and by index (the old rule) when not.
///
/// # Rules
/// - Reads the file into a value first, because the stackup may come after
///   the first item that names a layer.
///
/// # Dependencies
/// - crates/doc/src/layer_names.rs#Scope
/// - crates/doc/src/layer_names.rs#copper_count_of
/// - crates/doc/src/layer_names.rs#file_uses_stackup_names
impl<'de> Deserialize<'de> for Project {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let file = serde_json::Value::deserialize(deserializer)?;
        let _scope = layer_names::file_uses_stackup_names(&file)
            .then(|| layer_names::Scope::enter(layer_names::copper_count_of(&file)));
        Project::deserialize(file).map_err(de::Error::custom)
    }
}
impl Default for Project {
    fn default() -> Self {
        Self {
            library_table: Vec::new(),
            padstacks: Vec::new(),
            machine_profiles: Vec::new(),
            library: ProjectLibrary::default(),
            format: "pcbcraft".into(),
            version: FORMAT_VERSION,
            layer_naming: LayerNaming,
            name: "Untitled circuit".into(),
            unit: "mm".into(),
            components: vec![],
            nets: vec![],
            net_classes: vec![],
            class_pairs: vec![],
            sheets: vec![],
            root_sheet_name: None,
            page_settings: vec![],
            ports: vec![],
            schematic_pages: Default::default(),
            sheet_instances: vec![],
            bom_fields: vec![],
            manufacturers: vec![],
            compliance_settings: Default::default(),
            compliance_mutes: vec![],
            drawing_frame: DrawingFrame::default(),
            output_jobs: vec![],
            artifacts: vec![],
            packages: vec![],
            package_runs: vec![],
            panel: PanelSettings::default(),
            custom_checks: vec![],
            assumptions: vec![],
            programming_recovery: vec![],
            probes: vec![],
            pin_matrix: BTreeMap::new(),
            files: vec![],
            variants: vec![],
            graphic_groups: vec![],
            object_groups: vec![],
            locked_objects: vec![],
            reference_images: vec![],
            meta: Default::default(),
            decoupling: DecouplingRule::default(),
            eye_diagram: EyeDiagramSettings::default(),
            parameters: Default::default(),
            bindings: vec![],
            constraints: vec![],
            esd_max_distance_mm: default_esd_max_distance_mm(),
            stitch_distance_mm: default_stitch_distance_mm(),
            testpoint_ground_distance_mm: default_testpoint_ground_distance_mm(),
            crosstalk_gap_widths: default_crosstalk_gap_widths(),
            crosstalk_edge_fraction: default_crosstalk_edge_fraction(),
            rule_severity: Default::default(),
            rule_exclusions: Default::default(),
            rule_regions: Default::default(),
            companion_rules: vec![],
            part_links: BTreeMap::new(),
            wires: vec![],
            drawn_wires: vec![],
            graphics: vec![],
            labels: vec![],
            no_connects: vec![],
            export_trade: ExportTradeSettings::default(),
            board: Board::default(),
            auto_sync: true,
            board_only: false,
            reroute_parts: vec![],
            collab_seq: None,
        }
    }
}

/// One palette row used to place a common two-pin schematic part.
pub struct Template {
    /// Kind slug stored on the placed component.
    pub kind: &'static str,
    /// Name shown in the palette.
    pub label: &'static str,
    /// Reference prefix such as `R` or `C`.
    pub prefix: &'static str,
    /// Default value string for a new part of this kind.
    pub value: &'static str,
}
/// Bounded parse of a component value string for companion rule validation.
pub fn parse_companion_value(value: &str) -> Option<f64> {
    let mut s = value.trim().to_ascii_lowercase();
    if s.is_empty() {
        return None;
    }
    s = s
        .replace('ω', "")
        .replace("ohms", "")
        .replace("ohm", "")
        .replace(' ', "");
    let (num, scale) = if let Some(stripped) = s.strip_suffix("pf") {
        (stripped, 1e-12)
    } else if let Some(stripped) = s.strip_suffix("nf") {
        (stripped, 1e-9)
    } else if let Some(stripped) = s.strip_suffix("uf") {
        (stripped, 1e-6)
    } else if let Some(stripped) = s.strip_suffix("mf") {
        (stripped, 1e-3)
    } else if let Some(stripped) = s.strip_suffix('m') {
        (stripped, 1e6)
    } else if let Some(stripped) = s.strip_suffix('k') {
        (stripped, 1e3)
    } else {
        (s.as_str(), 1.0)
    };
    let v: f64 = num.parse().ok()?;
    if !v.is_finite() || v <= 0.0 {
        return None;
    }
    Some(v * scale)
}
/// One companion-part rule persisted on the project or copied from a profile row.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CompanionRule {
    /// Stable id of this rule, 1 to 64 bytes.
    pub id: String,
    /// Display name of this rule, 1 to 64 bytes.
    pub name: String,
    /// Net name patterns, at most 16, each 1 to 64 bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub net_patterns: Vec<String>,
    /// Required companion kind, 1 to 32 bytes.
    pub required_kind: String,
    /// Optional minimum companion value string, 1 to 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_min: Option<String>,
    /// Optional maximum companion value string, 1 to 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_max: Option<String>,
    /// Optional `before_kind` string, 1 to 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_kind: Option<String>,
    /// Optional `anchor_kind` string, 1 to 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor_kind: Option<String>,
    /// Optional `sink_kind` string, 1 to 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sink_kind: Option<String>,
    /// Optional companion count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
    /// Optional exact-count flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exactly: Option<bool>,
    /// Optional role string, at most 32 bytes when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// Finding code to emit; defaults to `missing_companion` when unset.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finding_code: Option<String>,
}
impl CompanionRule {
    fn valid(&self) -> bool {
        !self.id.trim().is_empty()
            && self.id.len() <= 64
            && !self.name.trim().is_empty()
            && self.name.len() <= 64
            && !self.required_kind.trim().is_empty()
            && self.required_kind.len() <= 32
            && self.net_patterns.len() <= 16
            && self
                .net_patterns
                .iter()
                .all(|p| !p.is_empty() && p.len() <= 64)
            && self
                .value_min
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self
                .value_max
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self
                .before_kind
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self
                .anchor_kind
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self
                .sink_kind
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
            && self.role.as_ref().is_none_or(|s| s.len() <= 32)
            && self
                .finding_code
                .as_ref()
                .is_none_or(|s| !s.is_empty() && s.len() <= 32)
    }
}
/// Built-in palette rows for resistor, LED, capacitor, connector and protection diode.
pub const TEMPLATES: &[Template] = &[
    Template {
        kind: "resistor",
        label: "Resistor",
        prefix: "R",
        value: "1k",
    },
    Template {
        kind: "led",
        label: "LED",
        prefix: "D",
        value: "LED",
    },
    Template {
        kind: "capacitor",
        label: "Capacitor",
        prefix: "C",
        value: "100nF",
    },
    Template {
        kind: "connector",
        label: "2-pin connector",
        prefix: "J",
        value: "Power",
    },
    Template {
        kind: "tvs",
        label: "Protection diode",
        prefix: "D",
        value: "TVS",
    },
];
/// Builds a two-pin schematic part for a palette kind or another vocabulary kind.
///
/// # Rules
/// - Palette kinds take the matching [`TEMPLATES`] value and pin names.
/// - Other valid kinds except `library` get a blank value and pins `1` and `2`.
/// - `library` and unknown kinds return `None`.
///
/// # Dependencies
/// - crates/doc/src/component_kind.rs
pub fn component_template(
    kind: &str,
    id: Id,
    reference: String,
    position: Point,
) -> Option<Component> {
    // Kinds outside the palette (an IC, a regulator, a sensor) still get a plain
    // two-pin part, so callers can place any kind the vocabulary allows.
    let palette = TEMPLATES.iter().find(|t| t.kind == kind);
    if palette.is_none() && !(is_valid_component_kind(kind) && kind != "library") {
        return None;
    }
    let value = palette.map_or("", |t| t.value);
    let names = if kind == "led" {
        ["A", "K"]
    } else if kind == "connector" {
        ["+", "−"]
    } else {
        ["1", "2"]
    };
    Some(Component {
        units: vec![],
        id,
        reference,
        value: value.into(),
        kind: kind.into(),
        position,
        rotation: 0.0,
        library_symbol: None,
        library_footprint: None,
        part: None,
        fields: vec![],
        sourcing: Default::default(),
        compliance: Default::default(),
        sheet: 0,
        pins: names
            .iter()
            .enumerate()
            .map(|(i, n)| Pin {
                number: (i + 1).to_string(),
                name: (*n).into(),
                offset: Point::new(if i == 0 { -5.0 } else { 5.0 }, 0.0),
                net: None,
                electrical_type: passive(),
                direction: None,
                unit: 1,
                appearances: vec![],
            })
            .collect(),
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    })
}
impl Project {
    /// Units a project may name: millimetre, mil and inch.
    pub const UNITS: [&'static str; 3] = ["mm", "mil", "inch"];

    /// The named parameter recorded under `name`, if the design has one.
    pub fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.parameters.get(name)
    }
    /// The bindings that follow the parameter `name`, in the order made.
    pub fn parameter_bindings<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a Binding> + 'a {
        self.bindings.iter().filter(move |b| b.parameter == name)
    }
    /// The live value of one object field, or None when no object carries it.
    pub fn field_value(&self, object: Id, field: Field) -> Option<f64> {
        let hole = self.board.holes.iter().find(|h| h.id == object);
        let via = self.board.vias.iter().find(|v| v.id == object);
        match field {
            Field::HoleDiameter => Some(hole?.diameter),
            Field::HoleX => Some(hole?.position.x),
            Field::HoleY => Some(hole?.position.y),
            Field::ViaDiameter => Some(via?.diameter),
            Field::ViaDrill => Some(via?.drill),
            Field::ViaX => Some(via?.position.x),
            Field::ViaY => Some(via?.position.y),
        }
    }
    /// True when `object` exists and can carry `field`.
    pub fn carries_field(&self, object: Id, field: Field) -> bool {
        if field.is_hole() {
            self.board.holes.iter().any(|h| h.id == object)
        } else {
            self.board.vias.iter().any(|v| v.id == object)
        }
    }
    /// Drop bindings whose object no longer exists, so deleting a bound hole
    /// or via never leaves a dangling reference behind.
    pub fn prune_bindings(&mut self) {
        let board = &self.board;
        self.bindings.retain(|b| {
            if b.field.is_hole() {
                board.holes.iter().any(|h| h.id == b.object)
            } else {
                board.vias.iter().any(|v| v.id == b.object)
            }
        });
    }
    /// Check the parameter table and its bindings: bounded names, values and
    /// notes, at most one binding per field, and every binding naming a
    /// parameter and an object that can carry that field.
    pub fn validate_parameters(&self) -> Result<(), String> {
        if self.parameters.len() > MAX_PARAMETERS {
            return Err("a project records at most 128 named parameters".into());
        }
        for (name, parameter) in &self.parameters {
            if !valid_parameter_name(name) {
                return Err(
                    "parameter names are 1 to 32 letters, digits or underscores and start with a letter or underscore"
                        .into(),
                );
            }
            if !valid_parameter_value(parameter.value) {
                return Err(
                    "parameter values are finite numbers within plus or minus 10000 mm".into(),
                );
            }
            if !valid_parameter_note(&parameter.note) {
                return Err("a parameter note fits 256 bytes".into());
            }
        }
        if self.bindings.len() > MAX_BINDINGS {
            return Err("a project binds at most 1024 object fields".into());
        }
        let mut bound = BTreeSet::new();
        for binding in &self.bindings {
            if !self.parameters.contains_key(&binding.parameter) {
                return Err("a binding names a parameter the project does not record".into());
            }
            if !self.carries_field(binding.object, binding.field) {
                return Err("a binding names an object that cannot carry that field".into());
            }
            if !bound.insert((binding.object, binding.field)) {
                return Err("one object field follows at most one parameter".into());
            }
        }
        Ok(())
    }

    /// The schematic component with this id, if the project has one.
    pub fn component(&self, id: Id) -> Option<&Component> {
        self.components.iter().find(|c| c.id == id)
    }
    /// The schematic component with this reference, if the project has one.
    pub fn component_by_reference(&self, reference: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.reference == reference)
    }
    /// Board-space corners of a rule area rectangle, or none when it is bound
    /// to a reference that has no placed footprint yet.
    pub fn rule_area_board_corners(&self, area: &RuleArea) -> Option<Vec<Point>> {
        let local = area.region.axis_corners();
        let Some(reference) = area.footprint_ref.as_deref() else {
            return Some(local.to_vec());
        };
        let component = self.component_by_reference(reference)?;
        let footprint = self
            .board
            .footprints
            .iter()
            .find(|f| f.component == component.id)?;
        Some(
            local
                .iter()
                .map(|corner| footprint.place(*corner))
                .collect(),
        )
    }
    /// The board footprint with this id, if the board has one.
    pub fn footprint(&self, id: Id) -> Option<&Footprint> {
        self.board.footprints.iter().find(|f| f.id == id)
    }
    /// The pin named by `r`, if that component and pin number exist.
    pub fn pin(&self, r: &PinRef) -> Option<&Pin> {
        self.component(r.component)?
            .pins
            .iter()
            .find(|p| p.number == r.pin)
    }
    /// World position of the pin named by `r`, in millimetres.
    pub fn pin_position(&self, r: &PinRef) -> Option<Point> {
        self.component(r.component)?
            .pin_world_position(&r.pin, r.unit)
    }
    /// Presentation-only orthogonal path that leaves pins in their outward direction.
    /// Wire crossings never implicitly connect nets; logical connectivity is explicit.
    pub fn wire_path(&self, w: &Wire) -> Option<Vec<Point>> {
        let a = self.pin_position(&w.from)?;
        let b = self.pin_position(&w.to)?;
        let direction = |r: &PinRef| -> Option<Point> {
            let pin = self.pin(r)?;
            let comp = self.component(r.component)?;
            let unit = r.unit.unwrap_or(pin.unit);
            let (offset, facing) = pin.geometry_at(unit)?;
            let local = if let Some(angle) = facing {
                Point::new(-angle.to_radians().cos(), angle.to_radians().sin())
            } else {
                offset
            };
            Some(local.rotate(-comp.unit_placement(unit)?.1))
        };
        let da = direction(&w.from)?;
        let db = direction(&w.to)?;
        Some(orthogonal_path(a, b, da, db))
    }
    /// The name of net `id`, or `"unassigned"` when no net has that id.
    pub fn net_name(&self, id: Id) -> &str {
        self.nets
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.name.as_str())
            .unwrap_or("unassigned")
    }
    /// Copper layer rows from the stackup table, in top-to-bottom order.
    pub fn copper_layer_records(&self) -> impl Iterator<Item = &LayerRecord> {
        self.board
            .layer_records
            .iter()
            .filter(|r| r.kind == "copper")
    }
    /// Face a stack row belongs to: the stated side, else derived from where
    /// the row sits relative to the copper rows. `None` when no row has that name.
    pub fn layer_side(&self, name: &str) -> Option<String> {
        let rows = &self.board.layer_records;
        let i = rows.iter().position(|r| r.name == name)?;
        if let Some(s) = &rows[i].side {
            return Some(s.clone());
        }
        let first = rows.iter().position(|r| r.kind == "copper");
        let last = rows.iter().rposition(|r| r.kind == "copper");
        Some(
            match (first, last) {
                (Some(f), _) if i < f => "top",
                (_, Some(l)) if i > l => "bottom",
                _ => "internal",
            }
            .to_string(),
        )
    }
    /// The copper row a mask, silk or paste row sits on: the stated link, else
    /// the outermost copper row on its side of the stack.
    pub fn linked_copper(&self, name: &str) -> Option<String> {
        let rows = &self.board.layer_records;
        let i = rows.iter().position(|r| r.name == name)?;
        let rec = &rows[i];
        if rec.kind == "copper" || rec.kind == "core" || rec.kind == "prepreg" {
            return None;
        }
        if !layer_kind_names_copper(&rec.kind) {
            return None;
        }
        if let Some(l) = &rec.linked_copper {
            return Some(l.clone());
        }
        let first = rows.iter().position(|r| r.kind == "copper")?;
        let last = rows.iter().rposition(|r| r.kind == "copper")?;
        if i < first {
            Some(rows[first].name.clone())
        } else if i > last {
            Some(rows[last].name.clone())
        } else {
            None
        }
    }
    /// Height and relative permittivity of the dielectric next to a copper
    /// row, for impedance estimates. Looks at the dielectric rows directly above
    /// and below and takes the thinner one. A row with no permittivity of its
    /// own uses `Board.er`. Returns `None` when neither row has a thickness.
    pub fn dielectric_beside(&self, copper_name: &str) -> Option<(f64, f64)> {
        let rows = &self.board.layer_records;
        let i = rows.iter().position(|r| r.name == copper_name)?;
        let neighbour = |j: Option<usize>| {
            let r = rows.get(j?)?;
            (r.is_dielectric() && r.thickness > 0.0).then_some(())?;
            Some((r.thickness, r.dk().unwrap_or(self.board.er)))
        };
        let above = neighbour(i.checked_sub(1));
        let below = neighbour(i.checked_add(1));
        match (above, below) {
            (Some(a), Some(b)) => Some(if a.0 <= b.0 { a } else { b }),
            (a, b) => a.or(b),
        }
    }
    /// How many routable copper layers exist. With no copper rows recorded,
    /// a board is treated as two layers (top and bottom).
    pub fn copper_layer_count(&self) -> u8 {
        self.board.copper_count()
    }
    /// The bottom copper layer of this board: the last stackup copper row.
    ///
    /// # Rules
    /// - Bottom is always the last copper layer. `Layer::Back` is the bottom only on a two-layer board.
    ///
    /// # Dependencies
    /// - crates/doc/src/lib.rs
    ///
    /// # Do not
    /// - Compare a track, zone, text or via end against `Layer::Back`; use [`Project::is_bottom`].
    pub fn bottom_layer(&self) -> Layer {
        Layer::from_index(self.copper_layer_count().saturating_sub(1)).unwrap_or(Layer::Back)
    }
    /// Whether `layer` is this board's bottom copper layer.
    ///
    /// Why: part sides and the "Bottom" choice use `Layer::Back` as a name for
    /// the bottom face, while copper items store the real stackup index.
    /// This accepts both, so callers need not know which one they hold.
    pub fn is_bottom(&self, layer: Layer) -> bool {
        layer == self.bottom_layer() || (layer == Layer::Back && self.copper_layer_count() <= 2)
    }
    /// The copper layer of the face a part sits on: top for `Layer::Front`,
    /// this board's bottom layer for anything else.
    pub fn face_layer(&self, side: Layer) -> Layer {
        if side == Layer::Front {
            Layer::Front
        } else {
            self.bottom_layer()
        }
    }
    /// Whether a pad has copper on `layer` of this board: through-hole pads on
    /// every copper layer, surface pads only on the face their part sits on.
    ///
    /// # Rules
    /// - Use this instead of [`Footprint::pad_on_copper`] whenever `layer` is a
    ///   stackup index that can be an inner layer or the bottom of a board with
    ///   more than two layers.
    pub fn pad_on_copper(&self, footprint: &Footprint, pad: &Pad, layer: Layer) -> bool {
        match pad.geometry.as_ref() {
            None => layer == Layer::Front,
            Some(g) if g.pad_type == "thru_hole" || g.layers.iter().any(|l| l == "*.Cu") => true,
            Some(_) => self.face_layer(footprint.board_side()) == layer,
        }
    }
    /// Whether unused inner pads are stripped from fabrication output.
    pub fn remove_unused_inner_pads_enabled(&self) -> bool {
        self.board
            .rules
            .as_ref()
            .and_then(|r| r.remove_unused_inner_pads)
            .unwrap_or_else(|| {
                FabRules::remove_unused_inner_pads_default(self.copper_layer_count())
            })
    }
    /// Top and bottom copper layers always keep through-hole and via pads.
    pub fn copper_layer_is_end(&self, layer: Layer) -> bool {
        let last = self.copper_layer_count().saturating_sub(1);
        layer.index() == 0 || layer.index() >= last
    }
    /// True when `id` names a part, footprint, copper item, board text,
    /// cutout, datum or drawn graphic, the kinds groups and locks cover.
    pub fn is_groupable(&self, id: Id) -> bool {
        self.components.iter().any(|c| c.id == id)
            || self.graphics.iter().any(|g| g.id == id)
            || self.board.footprints.iter().any(|f| f.id == id)
            || self.board.tracks.iter().any(|t| t.id == id)
            || self.board.vias.iter().any(|v| v.id == id)
            || self.board.zones.iter().any(|z| z.id == id)
            || self.board.cutouts.iter().any(|c| c.id == id)
            || self.board.datums.iter().any(|d| d.id == id)
            || self.board.texts.iter().any(|t| t.id == id)
    }
    /// True when `id` names an object `object.set_locked` may target.
    pub fn is_lockable(&self, id: Id) -> bool {
        self.is_groupable(id)
            || self.board.holes.iter().any(|h| h.id == id)
            || self.board.fiducials.iter().any(|f| f.id == id)
            || self.board.netties.iter().any(|t| t.id == id)
            || self.board.rule_areas.iter().any(|a| a.id == id)
            || self.labels.iter().any(|l| l.id == id)
            || self.ports.iter().any(|q| q.id == id)
    }
    /// True when the object is locked: a footprint by its own flag, any other
    /// kind by an entry in `locked_objects`.
    pub fn is_locked(&self, id: Id) -> bool {
        self.locked_objects.contains(&id)
            || self
                .board
                .footprints
                .iter()
                .any(|f| f.id == id && f.locked.unwrap_or(false))
    }
    /// Drop variant DNP lists, omitted-part notes and footprint swaps that no
    /// longer name a component, and notes on parts this build still populates.
    pub fn prune_variant_component_refs(&mut self) {
        if self.variants.is_empty() {
            return;
        }
        let live_components = live_component_lookup(&self.components);
        prune_variants_live_component_refs(&mut self.variants, &live_components);
    }
    /// Drop group members and lock entries whose object was deleted, dissolve
    /// groups left with fewer than two members, and prune variant refs for
    /// deleted components. Runs after every engine command so deletes never
    /// leave dangling ids.
    pub fn prune_object_refs(&mut self) {
        self.prune_probes();
        self.prune_assumptions();
        self.prune_programming_recovery();
        self.prune_variant_component_refs();
        if self.object_groups.is_empty()
            && self.locked_objects.is_empty()
            && self.constraints.is_empty()
        {
            return;
        }
        let groupable = |p: &Project, id: Id| p.is_groupable(id);
        let groups = std::mem::take(&mut self.object_groups);
        self.object_groups = groups
            .into_iter()
            .map(|mut g| {
                g.members.retain(|id| groupable(self, *id));
                g
            })
            .filter(|g| g.members.len() >= 2)
            .collect();
        let locked = std::mem::take(&mut self.locked_objects);
        self.locked_objects = locked
            .into_iter()
            .filter(|id| self.is_lockable(*id))
            .collect();
        self.prune_constraints();
    }
    /// The copper span of a via as (upper, lower) layers; an unset end is the
    /// outer layer on that side of this board.
    pub fn via_span(&self, via: &Via) -> (Layer, Layer) {
        let last = self.copper_layer_count().saturating_sub(1);
        (
            via.from_layer.unwrap_or(Layer::Front),
            via.to_layer
                .or_else(|| Layer::from_index(last).ok())
                .unwrap_or(Layer::Back),
        )
    }
    /// Every copper layer a via conducts on, top to bottom.
    pub fn via_span_layers(&self, via: &Via) -> Vec<Layer> {
        let (a, b) = self.via_span(via);
        (a.index()..=b.index())
            .filter_map(|i| Layer::from_index(i).ok())
            .collect()
    }
    /// Distance in millimetres from the upper to the lower span layer, taken
    /// from the stackup records; none when the stackup carries no such rows.
    pub fn via_depth(&self, via: &Via) -> Option<f64> {
        let (a, b) = self.via_span(via);
        self.layer_distance(a, b)
    }
    /// Kind of a via, derived from its span (never stored).
    pub fn via_kind(&self, via: &Via) -> ViaKind {
        let (a, b) = self.via_span(via);
        let last = self.copper_layer_count().saturating_sub(1);
        let outer_top = a.index() == 0;
        let outer_bottom = b.index() >= last;
        if outer_top && outer_bottom {
            return ViaKind::Through;
        }
        let micro = via.drill > 0.0
            && self
                .via_depth(via)
                .is_some_and(|d| d <= MICRO_VIA_MAX_DEPTH + 1e-9 && d / via.drill <= 1.0 + 1e-9);
        if micro {
            ViaKind::Micro
        } else if outer_top || outer_bottom {
            ViaKind::Blind
        } else {
            ViaKind::Buried
        }
    }
    /// Spans a via may use when no fabrication profile narrows them: top to
    /// bottom, and one layer deep from either outer layer.
    pub fn allowed_via_spans(&self) -> Vec<(Layer, Layer)> {
        let last = self.copper_layer_count().saturating_sub(1);
        let mut spans = vec![];
        if let (Ok(top), Ok(bottom)) = (Layer::from_index(0), Layer::from_index(last)) {
            spans.push((top, bottom));
            if last >= 2
                && let (Ok(second), Ok(before_last)) =
                    (Layer::from_index(1), Layer::from_index(last - 1))
            {
                spans.push((top, second));
                spans.push((before_last, bottom));
            }
        }
        for &(a, b) in &self.board.via_spans {
            if a < b
                && b <= last
                && let (Ok(a), Ok(b)) = (Layer::from_index(a), Layer::from_index(b))
                && !spans.contains(&(a, b))
            {
                spans.push((a, b));
            }
        }
        spans
    }
    /// Ordered copper layer indices from top (0) to bottom.
    pub fn copper_layers(&self) -> Vec<Layer> {
        (0..self.copper_layer_count())
            .filter_map(|i| Layer::from_index(i).ok())
            .collect()
    }
    /// Gerber-style copper name for a layer index on this board.
    pub fn layer_name(&self, layer: Layer) -> String {
        let idx = layer.index();
        let copper: Vec<_> = self.copper_layer_records().collect();
        if !copper.is_empty() {
            if let Some(rec) = copper.get(idx as usize) {
                return rec.name.clone();
            }
        } else if idx == 0 {
            return "F.Cu".into();
        } else if idx == 1 {
            return "B.Cu".into();
        }
        if idx == 0 {
            "F.Cu".into()
        } else if idx + 1 == self.copper_layer_count() {
            "B.Cu".into()
        } else {
            format!("In{}.Cu", idx)
        }
    }
    /// Position-based copper name: `F.Cu` top, `B.Cu` last, `In<i>.Cu` inner.
    /// A bare `Layer` has no stackup, so index 1 serialises as `B.Cu`.
    ///
    /// # Rules
    /// - Always reads back to the same index through [`Project::resolve_copper_layer`].
    /// - Independent of the names a stackup row was given.
    ///
    /// # Dependencies
    /// - crates/doc/src/lib.rs
    ///
    /// # Do not
    /// - Put `json!(layer)` in a command when a project is at hand.
    pub fn layer_key(&self, layer: Layer) -> String {
        self.board.copper_key(layer.index())
    }
    /// Map a copper layer string from a command or file to a layer index.
    pub fn resolve_copper_layer(&self, s: &str) -> Result<Layer, String> {
        Layer::from_index(self.board.resolve_copper_index(s)?)
    }
    fn copper_layer_valid(&self, layer: Layer) -> bool {
        layer.index() < self.copper_layer_count()
    }
    /// Rewrite the copper layer index of every board object that names one:
    /// tracks, zones, board text, assembly marks, rule areas and the ends of
    /// vias that stop short of the outer layers. Used when the stackup gains,
    /// loses or reorders a copper layer, so copper keeps the layer it was on.
    pub fn remap_copper_layers(&mut self, map: impl Fn(u8) -> u8) {
        let to = |l: Layer| Layer(map(l.index()));
        for t in &mut self.board.tracks {
            t.layer = to(t.layer);
        }
        for z in &mut self.board.zones {
            z.layer = to(z.layer);
        }
        for t in &mut self.board.texts {
            t.layer = to(t.layer);
        }
        for f in &mut self.board.fiducials {
            f.layer = to(f.layer);
        }
        for a in &mut self.board.rule_areas {
            a.layer = a.layer.map(to);
        }
        for v in &mut self.board.vias {
            v.from_layer = v.from_layer.map(to);
            v.to_layer = v.to_layer.map(to);
        }
    }
    /// True when `layer` is neither the top nor the bottom copper row.
    pub fn is_inner_copper_layer(&self, layer: Layer) -> bool {
        let count = self.copper_layer_count();
        let i = layer.index();
        i > 0 && i + 1 < count
    }
    /// Recorded plane role for a copper layer, if it is not plain signal routing.
    pub fn copper_layer_plane_role(&self, layer: Layer) -> Option<&str> {
        self.board
            .copper_layer_roles
            .get(layer.index() as usize)
            .and_then(|r| r.as_deref())
            .filter(|r| *r != "signal")
    }
    /// True when the layer is marked as a ground or power plane.
    pub fn copper_layer_is_plane(&self, layer: Layer) -> bool {
        matches!(
            self.copper_layer_plane_role(layer),
            Some("ground") | Some("power")
        )
    }
    fn trim_copper_layer_roles(&mut self) {
        let count = self.copper_layer_count() as usize;
        self.board.copper_layer_roles.truncate(count);
        while self
            .board
            .copper_layer_roles
            .last()
            .is_some_and(|r| r.is_none())
        {
            self.board.copper_layer_roles.pop();
        }
    }
    /// Keep plane roles aligned when copper layer indices move.
    pub fn remap_copper_layer_roles(&mut self, map: impl Fn(u8) -> u8) {
        let count = self.copper_layer_count() as usize;
        let mut next = vec![None; count];
        for (i, role) in self.board.copper_layer_roles.iter().enumerate() {
            if let Some(role) = role.clone() {
                let ni = map(i as u8) as usize;
                if ni < count {
                    next[ni] = Some(role);
                }
            }
        }
        self.board.copper_layer_roles = next;
        self.trim_copper_layer_roles();
    }
    /// Set or clear the design role of one inner copper layer.
    pub fn set_copper_layer_plane_role(&mut self, layer: Layer, role: &str) -> Result<(), String> {
        if !COPPER_LAYER_PLANE_ROLES.contains(&role) {
            return Err("role must be signal, ground or power".into());
        }
        if !self.is_inner_copper_layer(layer) {
            return Err("only inner copper layers carry a plane role".into());
        }
        let i = layer.index() as usize;
        if i >= self.copper_layer_count() as usize {
            return Err("layer is not on this board".into());
        }
        if self.board.copper_layer_roles.len() <= i {
            self.board.copper_layer_roles.resize(i + 1, None);
        }
        self.board.copper_layer_roles[i] = if role == "signal" {
            None
        } else {
            Some(role.into())
        };
        self.trim_copper_layer_roles();
        Ok(())
    }
    /// True when any board object sits on copper layer `index`.
    pub fn copper_layer_in_use(&self, index: u8) -> bool {
        let b = &self.board;
        b.tracks.iter().any(|t| t.layer.index() == index)
            || b.zones.iter().any(|z| z.layer.index() == index)
            || b.texts.iter().any(|t| t.layer.index() == index)
            || b.fiducials.iter().any(|f| f.layer.index() == index)
            || b.rule_areas
                .iter()
                .any(|a| a.layer.is_some_and(|l| l.index() == index))
            || b.vias.iter().any(|v| {
                v.from_layer.is_some_and(|l| l.index() == index)
                    || v.to_layer.is_some_and(|l| l.index() == index)
            })
    }
    /// Highest copper index referenced by board objects, if any.
    pub fn max_copper_layer_index_used(&self) -> Option<u8> {
        let mut max: Option<u8> = None;
        let mut bump = |layer: Layer| {
            max = Some(max.map_or(layer.index(), |m| m.max(layer.index())));
        };
        for t in &self.board.tracks {
            bump(t.layer);
        }
        for z in &self.board.zones {
            bump(z.layer);
        }
        for t in &self.board.texts {
            bump(t.layer);
        }
        for f in &self.board.fiducials {
            bump(f.layer);
        }
        for a in &self.board.rule_areas {
            if let Some(l) = a.layer {
                bump(l);
            }
        }
        max
    }
    /// Plain reason when shrinking the stack would orphan board objects.
    pub fn stack_shrink_blocked_reason(&self, new_copper_count: u8) -> Option<String> {
        let max = self.max_copper_layer_index_used()?;
        if new_copper_count == 0 || max >= new_copper_count {
            let mut kinds = Vec::new();
            let limit = new_copper_count;
            if self.board.tracks.iter().any(|t| t.layer.index() >= limit) {
                kinds.push("track");
            }
            if self.board.zones.iter().any(|z| z.layer.index() >= limit) {
                kinds.push("zone");
            }
            if self.board.texts.iter().any(|t| t.layer.index() >= limit) {
                kinds.push("text");
            }
            if self
                .board
                .fiducials
                .iter()
                .any(|f| f.layer.index() >= limit)
            {
                kinds.push("fiducial");
            }
            if self
                .board
                .rule_areas
                .iter()
                .any(|a| a.layer.is_some_and(|l| l.index() >= limit))
            {
                kinds.push("rule area");
            }
            Some(format!(
                "copper stack shrink blocked by {} on layer index {}",
                kinds.join(", "),
                max
            ))
        } else {
            None
        }
    }
    /// Schematic pages that carry a net through a component pin or a hierarchy port.
    pub fn net_pages(&self, net: Id) -> Vec<Id> {
        if !self.nets.iter().any(|n| n.id == net) {
            return vec![];
        }
        let mut pages = BTreeSet::new();
        for component in &self.components {
            if component
                .pins
                .iter()
                .any(|pin| pin.net.is_some_and(|n| n == net))
            {
                pages.insert(component.sheet);
            }
        }
        for port in &self.ports {
            if port.net == net {
                pages.insert(port.sheet);
            }
        }
        pages.into_iter().collect()
    }
    /// All schematic pages that carry `net`, including pins, ports, drawn wires and labels.
    pub fn net_all_pages(&self, net: Id) -> Vec<Id> {
        if !self.nets.iter().any(|n| n.id == net) {
            return vec![];
        }
        let mut pages: BTreeSet<Id> = self.net_pages(net).into_iter().collect();
        for w in &self.drawn_wires {
            if w.net == Some(net) {
                pages.insert(self.schematic_drawn_wire_page(w));
            }
        }
        for l in &self.labels {
            if l.net == net {
                pages.insert(self.schematic_label_page(l));
            }
        }
        pages.into_iter().collect()
    }
    /// True when `name` is a standard power or ground rail name.
    pub fn is_power_net_name(name: &str) -> bool {
        let n = name.trim().to_ascii_uppercase();
        let n = n.trim_start_matches(['+', '-']);
        if n.is_empty() || n == "UNASSIGNED" {
            return false;
        }
        if n.starts_with("GND") || matches!(n, "VSS" | "0V" | "EARTH" | "AGND" | "DGND" | "PGND") {
            return true;
        }
        let digit_v = n.chars().next().is_some_and(|c| c.is_ascii_digit())
            && n.chars().any(|c| c == 'V')
            && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '.');
        n.starts_with("VCC")
            || n.starts_with("VDD")
            || matches!(n, "VBUS" | "VIN" | "VBAT" | "V")
            || digit_v
    }
    /// Why `net` cannot be set private, or `None` when it is allowed.
    pub fn net_private_block_reason(&self, net: Id) -> Option<NetPrivateBlock> {
        if self
            .labels
            .iter()
            .any(|l| l.net == net && (l.kind == "power" || l.kind == "global"))
            || self.ports.iter().any(|p| p.net == net)
        {
            return Some(NetPrivateBlock::SymbolOrPort);
        }
        if Self::is_power_net_name(self.net_name(net)) {
            return Some(NetPrivateBlock::PowerName);
        }
        None
    }
    /// True when `net` may be set private: nets carrying power symbols, global
    /// labels, hierarchy ports or power rail names are always public.
    pub fn net_allows_private(&self, net: Id) -> bool {
        self.net_private_block_reason(net).is_none()
    }
    fn schematic_wire_page(&self, wire: &Wire) -> Option<Id> {
        let from = self.component(wire.from.component)?.sheet;
        let to = self.component(wire.to.component)?.sheet;
        if from == to { Some(from) } else { None }
    }
    /// The page a label shows on: the recorded page, else the page of the nearest part pin
    /// or port on its net, the Main page when none is found.
    pub fn schematic_label_page(&self, label: &Label) -> Id {
        if let Some(page) = self.recorded_page(label.id) {
            return page;
        }
        if label.kind == "junction" {
            for wire in &self.wires {
                if wire.net != label.net {
                    continue;
                }
                if let Some(path) = self.wire_path(wire)
                    && path
                        .iter()
                        .any(|point| point.distance(label.position) < 0.05)
                    && let Some(page) = self.schematic_wire_page(wire)
                {
                    return page;
                }
            }
        }
        let mut best = (f64::INFINITY, 0);
        for component in &self.components {
            for pin in &component.pins {
                if pin.net.is_some_and(|n| n == label.net)
                    && let Some(position) = component.pin_position(&pin.number)
                {
                    let reach = position.distance(label.position);
                    if reach < best.0 {
                        best = (reach, component.sheet);
                    }
                }
            }
        }
        for port in &self.ports {
            if port.net == label.net {
                let reach = port.position.distance(label.position);
                if reach < best.0 {
                    best = (reach, port.sheet);
                }
            }
        }
        best.1
    }
    /// Schematic page of the pin or port nearest an end of `wire` on the same net.
    ///
    /// A wire with no net, or with no matching pin or port, reports page 0.
    pub fn schematic_drawn_wire_page(&self, wire: &DrawnWire) -> Id {
        if let Some(page) = self.recorded_page(wire.id) {
            return page;
        }
        let Some(net) = wire.net else {
            return 0;
        };
        let mut best = (f64::INFINITY, 0);
        for anchor in [wire.points.first(), wire.points.last()]
            .into_iter()
            .flatten()
        {
            for component in &self.components {
                for pin in &component.pins {
                    if pin.net.is_some_and(|n| n == net)
                        && let Some(position) = component.pin_position(&pin.number)
                    {
                        let reach = position.distance(*anchor);
                        if reach < best.0 {
                            best = (reach, component.sheet);
                        }
                    }
                }
            }
            for port in &self.ports {
                if port.net == net {
                    let reach = port.position.distance(*anchor);
                    if reach < best.0 {
                        best = (reach, port.sheet);
                    }
                }
            }
        }
        best.1
    }
    /// The name page `id` was given, or `None` for a Main page nobody renamed or an unknown id.
    pub fn page_name(&self, id: Id) -> Option<&str> {
        if id == 0 {
            return self.root_sheet_name.as_deref().filter(|n| !n.is_empty());
        }
        self.sheets
            .iter()
            .find(|s| s.id == id)
            .map(|s| s.name.as_str())
    }
    /// Drop the title an older file stored for a page: the page name is the one title, and a
    /// page keeps the name it shows. A title becomes the name only when the page had none
    /// (an empty first page name), and only when no other page uses it.
    pub fn adopt_legacy_page_titles(&mut self) {
        let settings = std::mem::take(&mut self.page_settings);
        for mut s in settings {
            let title = std::mem::take(&mut s.legacy_title);
            let title = title.trim();
            let taken = self.sheets.iter().any(|x| x.name == title);
            if s.sheet == 0
                && !title.is_empty()
                && title.len() <= 128
                && !taken
                && self.root_sheet_name.as_deref() == Some("")
            {
                self.root_sheet_name = Some(title.to_owned());
            }
            self.page_settings.push(s);
        }
    }
    /// The settings of page `sheet`, or the defaults when it has no record.
    pub fn page_settings_of(&self, sheet: Id) -> PageSettings {
        self.page_settings
            .iter()
            .find(|s| s.sheet == sheet)
            .cloned()
            .unwrap_or_else(|| PageSettings::new(sheet))
    }
    /// True when a schematic object should appear on the given page.
    pub fn on_schematic_page(&self, page: Id, object: Id) -> bool {
        if let Some(component) = self.components.iter().find(|c| c.id == object) {
            return component.sheet == page;
        }
        if let Some(port) = self.ports.iter().find(|p| p.id == object) {
            return port.sheet == page;
        }
        if let Some(wire) = self.wires.iter().find(|w| w.id == object) {
            return self.schematic_wire_page(wire) == Some(page);
        }
        if let Some(wire) = self.drawn_wires.iter().find(|w| w.id == object) {
            return self.schematic_drawn_wire_page(wire) == page;
        }
        if let Some(label) = self.labels.iter().find(|l| l.id == object) {
            return self.schematic_label_page(label) == page;
        }
        if let Some(flag) = self.no_connects.iter().find(|f| f.id == object) {
            return self
                .component(flag.pin.component)
                .is_some_and(|c| c.sheet == page);
        }
        if let Some(graphic) = self.graphics.iter().find(|g| g.id == object) {
            return graphic.layer == "schematic" && page == 0;
        }
        false
    }
    /// The net class a net belongs to, if it belongs to one.
    pub fn net_class(&self, net: Id) -> Option<&NetClass> {
        self.net_classes.iter().find(|c| c.nets.contains(&net))
    }
    /// The id of the net class a net belongs to, if any.
    pub fn net_class_id(&self, net: Id) -> Option<Id> {
        self.net_class(net).map(|c| c.id)
    }
    /// True when return-path and related SI checks should treat this net as fast.
    pub fn net_is_fast(&self, net: Id) -> bool {
        if self.net_class(net).is_some_and(|c| c.fast) {
            return true;
        }
        self.board
            .diff_pairs
            .iter()
            .any(|pair| pair.net_p == net || pair.net_n == net)
    }
    /// Severity a check code should report at: the project override when it
    /// names a real level, otherwise the check's own default.
    pub fn rule_severity(&self, code: &str, default: &str) -> String {
        match self.rule_severity.get(code).map(String::as_str) {
            Some("error") | Some("warning") | Some("info") => self.rule_severity[code].clone(),
            _ => default.to_string(),
        }
    }
    /// True when a check code has been silenced for this design.
    pub fn rule_disabled(&self, code: &str) -> bool {
        self.rule_severity.get(code).is_some_and(|s| s == "off")
    }
    /// True when `type_name` is one of [`PIN_ELECTRICAL_TYPES`].
    pub fn pin_electrical_type_valid(type_name: &str) -> bool {
        PIN_ELECTRICAL_TYPES.contains(&type_name)
    }
    /// ERC level for a pin-type pair, including project overrides.
    pub fn pin_matrix_level(&self, type_a: &str, type_b: &str) -> String {
        let key = pin_matrix_key(type_a, type_b);
        self.pin_matrix
            .get(&key)
            .cloned()
            .unwrap_or_else(|| default_pin_matrix_level(type_a, type_b).to_string())
    }
    /// True when a finding for `code` naming exactly these objects has been
    /// excluded: every named object must sit on that code's exclusion list.
    pub fn rule_excluded(&self, code: &str, objects: &[Id]) -> bool {
        !objects.is_empty()
            && self
                .rule_exclusions
                .get(code)
                .is_some_and(|ids| objects.iter().all(|o| ids.contains(o)))
    }
    /// True when a finding of `code` naming `objects` falls inside one of
    /// that code's rectangular regions: every named object must have a
    /// position and all of them must sit inside the same rectangle. A net
    /// counts when every track midpoint on it sits in the rectangle.
    pub fn rule_region_excluded(&self, code: &str, objects: &[Id]) -> bool {
        let Some(regions) = self.rule_regions.get(code) else {
            return false;
        };
        !objects.is_empty()
            && regions
                .iter()
                .any(|r| objects.iter().all(|o| self.object_in_rule_region(*o, r)))
    }
    fn object_in_rule_region(&self, id: Id, region: &RuleRegion) -> bool {
        let inside = |p: Point| {
            p.x >= region.x
                && p.x <= region.x + region.width
                && p.y >= region.y
                && p.y <= region.y + region.height
        };
        if let Some(p) = self.object_position(id) {
            return inside(p);
        }
        if !self.nets.iter().any(|n| n.id == id) {
            return false;
        }
        let tracks: Vec<&Track> = self.board.tracks.iter().filter(|t| t.net == id).collect();
        !tracks.is_empty()
            && tracks.iter().all(|t| {
                inside(Point::new(
                    (t.start.x + t.end.x) / 2.0,
                    (t.start.y + t.end.y) / 2.0,
                ))
            })
    }
    /// Where a datum sits now: the centre of its hole when tied to one that
    /// still exists, otherwise its own position.
    pub fn datum_position(&self, datum: &Datum) -> Point {
        datum
            .hole
            .and_then(|id| self.board.holes.iter().find(|h| h.id == id))
            .map_or(datum.position, Hole::center)
    }
    /// True when the point lies inside the board outline or rectangle.
    pub fn board_contains(&self, point: Point) -> bool {
        match &self.board.outline {
            Some(_) => pcbcraft_geom::point_in_polygon(
                point,
                &self.board.edge_ring(VALIDATION_CHORD_ERROR),
            ),
            None => {
                point.x >= 0.0
                    && point.y >= 0.0
                    && point.x <= self.board.width
                    && point.y <= self.board.height
            }
        }
    }
    /// The position that represents a design object for region tests: track
    /// midpoints, via and footprint anchors, zone centroids, cutout centres.
    pub fn object_position(&self, id: Id) -> Option<Point> {
        let b = &self.board;
        if let Some(t) = b.tracks.iter().find(|t| t.id == id) {
            return Some(Point::new(
                (t.start.x + t.end.x) / 2.0,
                (t.start.y + t.end.y) / 2.0,
            ));
        }
        if let Some(v) = b.vias.iter().find(|v| v.id == id) {
            return Some(v.position);
        }
        if let Some(d) = b.datums.iter().find(|d| d.id == id) {
            return Some(self.datum_position(d));
        }
        if let Some(z) = b.zones.iter().find(|z| z.id == id) {
            let n = z.outline.len().saturating_sub(1);
            if n == 0 {
                return None;
            }
            let sx: f64 = z.outline[..n].iter().map(|p| p.x).sum();
            let sy: f64 = z.outline[..n].iter().map(|p| p.y).sum();
            return Some(Point::new(sx / n as f64, sy / n as f64));
        }
        if let Some(c) = b.cutouts.iter().find(|c| c.id == id) {
            return Some(c.center());
        }
        if let Some(l) = b.user_layers.iter().find(|l| l.id == id) {
            return l.shapes.first().map(ArtShape::anchor);
        }
        if let Some(f) = b.footprints.iter().find(|f| f.id == id) {
            return Some(f.position);
        }
        if let Some(t) = b.texts.iter().find(|t| t.id == id) {
            return Some(t.position);
        }
        if let Some(c) = self.components.iter().find(|c| c.id == id) {
            return Some(c.position);
        }
        None
    }
    /// Minimum clearance required between copper on `a` and copper on `b`:
    /// the board default, raised by the class of either net when classified.
    pub fn required_clearance(&self, a: Id, b: Id) -> f64 {
        let mut best = [a, b]
            .iter()
            .map(|net| {
                self.net_class(*net)
                    .map(|c| c.clearance)
                    .unwrap_or(self.board.clearance)
            })
            .max_by(f64::total_cmp)
            .unwrap_or(self.board.clearance);
        if let (Some(ca), Some(cb)) = (self.net_class_id(a), self.net_class_id(b)) {
            for rule in &self.class_pairs {
                if (rule.class_a == ca && rule.class_b == cb)
                    || (rule.class_a == cb && rule.class_b == ca)
                {
                    best = best.max(rule.clearance);
                }
            }
        }
        if let Some(rule) = self
            .board
            .pair_rules
            .iter()
            .find(|r| (r.a == a && r.b == b) || (r.a == b && r.b == a))
            && rule.clearance > best
        {
            best = rule.clearance;
        }
        best
    }
    /// Minimum copper separation for a pair of copper items whose midpoints
    /// sit at the given positions on the given layers. A rule area that
    /// covers both midpoints, and matches the pair's nets and layers when
    /// those filters are set, raises the requirement; it never lowers it.
    pub fn required_clearance_at(
        &self,
        a: Id,
        b: Id,
        at_a: Point,
        at_b: Point,
        layer_a: Layer,
        layer_b: Layer,
    ) -> f64 {
        let mut best = self.required_clearance(a, b);
        for area in &self.board.rule_areas {
            if area.clearance <= best {
                continue;
            }
            if area.net.is_some_and(|n| a != n && b != n) {
                continue;
            }
            if area.layer.is_some_and(|l| layer_a != l && layer_b != l) {
                continue;
            }
            let Some(corners) = self.rule_area_board_corners(area) else {
                continue;
            };
            let inside = |p: Point| pcbcraft_geom::point_in_polygon(p, &corners);
            if inside(at_a) && inside(at_b) {
                best = area.clearance;
            }
        }
        best
    }
    /// The drawn layer with this id, if any.
    pub fn user_layer(&self, id: Id) -> Option<&ArtLayer> {
        self.board.user_layers.iter().find(|l| l.id == id)
    }
    /// Every object id the project currently holds, in a fixed collection order.
    ///
    /// # Rules
    /// - Includes schematic objects, board objects, artifacts, probes and library parts.
    /// - Does not include nets' member lists or library symbols and footprints.
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.components
            .iter()
            .map(|x| x.id)
            .chain(self.sheets.iter().map(|x| x.id))
            .chain(self.ports.iter().map(|x| x.id))
            .chain(self.nets.iter().map(|x| x.id))
            .chain(self.net_classes.iter().map(|x| x.id))
            .chain(self.wires.iter().map(|x| x.id))
            .chain(self.drawn_wires.iter().map(|x| x.id))
            .chain(self.graphics.iter().map(|x| x.id))
            .chain(self.reference_images.iter().map(|x| x.id))
            .chain(self.labels.iter().map(|x| x.id))
            .chain(self.no_connects.iter().map(|x| x.id))
            .chain(self.board.footprints.iter().map(|x| x.id))
            .chain(self.board.tracks.iter().map(|x| x.id))
            .chain(self.board.vias.iter().map(|x| x.id))
            .chain(self.board.zones.iter().map(|x| x.id))
            .chain(self.board.cutouts.iter().map(|x| x.id))
            .chain(self.board.holes.iter().map(|x| x.id))
            .chain(self.board.datums.iter().map(|x| x.id))
            .chain(self.board.fiducials.iter().map(|x| x.id))
            .chain(self.board.netties.iter().map(|x| x.id))
            .chain(self.board.diff_pairs.iter().map(|x| x.id))
            .chain(self.board.length_groups.iter().map(|x| x.id))
            .chain(self.board.rule_areas.iter().map(|x| x.id))
            .chain(self.board.user_layers.iter().map(|x| x.id))
            .chain(self.board.texts.iter().map(|x| x.id))
            .chain(self.artifacts.iter().map(|x| x.id))
            .chain(self.probes.iter().map(|x| x.id))
            .chain(self.library.parts.iter().map(|x| x.id))
    }
    /// records that exist in the project library.
    pub fn validate_part_links(&self) -> Result<(), String> {
        if self.part_links.len() > MAX_ITEMS {
            return Err("part link limit reached (2048)".into());
        }
        let component_ids: BTreeSet<_> = self.components.iter().map(|c| c.id).collect();
        let record_components: BTreeSet<_> = self
            .library
            .part_components
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        let orderables: BTreeSet<_> = self
            .library
            .orderable_parts
            .iter()
            .map(|o| o.id.as_str())
            .collect();
        for (id, link) in &self.part_links {
            if !component_ids.contains(id) {
                return Err("part link names a missing component".into());
            }
            if !record_components.contains(link.component_id.as_str()) {
                return Err("part link names a missing component record".into());
            }
            if let Some(orderable_id) = &link.orderable_part_id {
                let Some(orderable) = self
                    .library
                    .orderable_parts
                    .iter()
                    .find(|o| o.id == *orderable_id)
                else {
                    return Err("part link names a missing orderable part record".into());
                };
                if orderable.component_id != link.component_id {
                    return Err("orderable part record does not match the component record".into());
                }
                if !orderables.contains(orderable_id.as_str()) {
                    return Err("part link names a missing orderable part record".into());
                }
            }
        }
        Ok(())
    }

    /// Checks the whole project against size, identity and reference rules.
    ///
    /// # Rules
    /// - Format is `pcbcraft` and version is 1 through [`FORMAT_VERSION`].
    /// - Object ids from [`Project::ids`] are unique and nonzero. The project holds at most [`MAX_OBJECTS`] objects.
    /// - `unit` is one of [`Project::UNITS`]. Nested records run their own checks first.
    ///
    /// # Dependencies
    /// - crates/doc/src/sheet_instances.rs
    ///
    /// # Do not
    /// - Treat a passing check as a full electrical or fabrication review.
    pub fn validate(&self) -> Result<(), String> {
        self.library.validate()?;
        self.validate_part_links()?;
        self.export_trade.validate()?;
        self.validate_parameters()?;
        self.validate_constraints()?;
        validate_sheet_instances(self)?;
        self.validate_manufacturers()?;
        self.compliance_settings.validate()?;
        self.validate_compliance_mutes()?;
        self.validate_assumptions()?;
        self.validate_programming_recovery()?;
        self.validate_probes()?;
        let pair_ids: Vec<Id> = self.board.diff_pairs.iter().map(|p| p.id).collect();
        self.eye_diagram.validate(&pair_ids)?;
        if self
            .components
            .iter()
            .map(|c| 1 + c.units.len())
            .sum::<usize>()
            > MAX_ITEMS
        {
            return Err("schematic unit limit reached (2048)".into());
        }
        if self.padstacks.len() > 256 {
            return Err("the design defines at most 256 padstacks".into());
        }
        if self.machine_profiles.len() > MAX_ITEMS {
            return Err("machine profile limit reached (2048)".into());
        }
        let mut profile_ids = BTreeSet::new();
        for profile in &self.machine_profiles {
            profile.validate()?;
            if !profile_ids.insert(&profile.id) {
                return Err("machine profile ids must be unique".into());
            }
        }
        for stack in &self.padstacks {
            if stack.name.is_empty()
                || stack.name.len() > 64
                || !["circle", "rect", "oval", "roundrect"].contains(&stack.shape.as_str())
                || !positive(stack.size.x)
                || !positive(stack.size.y)
                || stack.size.x > 100.0
                || stack.size.y > 100.0
                || (stack.shape == "circle" && (stack.size.x - stack.size.y).abs() > 1e-6)
                || stack
                    .drill
                    .is_some_and(|d| !positive(d) || d >= stack.size.x.min(stack.size.y))
                || (stack.shape == "roundrect"
                    && !stack.roundrect_ratio.is_some_and(|r| r > 0.0 && r <= 0.5))
                || (stack.shape != "roundrect" && stack.roundrect_ratio.is_some_and(|r| r > 0.0))
                || self
                    .padstacks
                    .iter()
                    .filter(|s| s.name == stack.name)
                    .count()
                    > 1
            {
                return Err(
                    "padstacks need a unique name, a supported shape, a positive size and a drill smaller than the copper"
                        .into(),
                );
            }
        }
        if self.library_table.len() > 64 {
            return Err("the library table holds at most 64 entries".into());
        }
        for link in &self.library_table {
            if link.name.is_empty()
                || link.name.len() > 64
                || link.name.contains(['/', '\\'])
                || link.path.is_empty()
                || link.path.len() > 1024
            {
                return Err(
                    "library nicknames are 1 to 64 path-safe characters with a folder".into(),
                );
            }
            if self
                .library_table
                .iter()
                .filter(|l| l.name == link.name)
                .count()
                > 1
            {
                return Err("library table nicknames must be unique".into());
            }
        }
        if self.format != "pcbcraft" || !(1..=FORMAT_VERSION).contains(&self.version) {
            return Err("unsupported project format/version".into());
        }
        if !Self::UNITS.contains(&self.unit.as_str()) {
            return Err("project unit must be mm, mil or inch".into());
        }
        if !self.esd_max_distance_mm.is_finite()
            || self.esd_max_distance_mm < 0.5
            || self.esd_max_distance_mm > 100.0
        {
            return Err("esd distance must be 0.5 to 100 mm".into());
        }
        if !self.stitch_distance_mm.is_finite()
            || self.stitch_distance_mm < 0.1
            || self.stitch_distance_mm > 50.0
        {
            return Err("stitching distance must be 0.1 to 50 mm".into());
        }
        if !self.testpoint_ground_distance_mm.is_finite()
            || self.testpoint_ground_distance_mm < 0.1
            || self.testpoint_ground_distance_mm > 50.0
        {
            return Err("test point ground distance must be 0.1 to 50 mm".into());
        }
        if !(1.0..=10.0).contains(&self.crosstalk_gap_widths) {
            return Err("crosstalk gap must be 1 to 10 trace widths".into());
        }
        if !(0.05..=1.0).contains(&self.crosstalk_edge_fraction) {
            return Err("crosstalk edge fraction must be 0.05 to 1".into());
        }
        self.decoupling.validate()?;
        if self.panel.enabled {
            self.panel.validate_fields()?;
        }
        self.drawing_frame.validate()?;
        if self.name.is_empty() || self.name.len() > 256 {
            return Err("project name must be 1–256 bytes".into());
        }
        if self.sheets.len() > 128 {
            return Err("a schematic supports at most 128 sheets".into());
        }
        if self.ports.len() > 256 {
            return Err("a schematic supports at most 256 ports".into());
        }
        let mut port_names = BTreeSet::new();
        for port in &self.ports {
            if port.name.is_empty() || port.name.len() > 63 {
                return Err("port name must be 1 to 63 bytes".into());
            }
            if !port_names.insert((port.sheet, &port.name)) {
                return Err("duplicate port name on one page".into());
            }
            if !port.position.valid() {
                return Err("port position is out of range".into());
            }
        }
        let mut sheet_names = BTreeSet::new();
        if let Some(name) = &self.root_sheet_name {
            if name.is_empty() || name.len() > 128 {
                return Err("sheet name must be 1 to 128 bytes".into());
            }
            if !sheet_names.insert(name) {
                return Err("duplicate sheet name".into());
            }
        }
        for s in &self.sheets {
            if s.name.is_empty() || s.name.len() > 128 {
                return Err("sheet name must be 1–128 bytes".into());
            }
            if !sheet_names.insert(&s.name) {
                return Err("duplicate sheet name".into());
            }
            if let Some(parent) = s.parent {
                if parent == s.id {
                    return Err("a sheet cannot be its own parent".into());
                }
                if parent != 0 && !self.sheets.iter().any(|other| other.id == parent) {
                    return Err("sheet parent does not exist".into());
                }
                let mut depth = 0usize;
                let mut walk = parent;
                for _ in 0..=8 {
                    if walk == 0 {
                        break;
                    }
                    depth += 1;
                    if depth > 8 {
                        return Err("sheet hierarchy is too deep".into());
                    }
                    let Some(node) = self.sheets.iter().find(|other| other.id == walk) else {
                        return Err("sheet parent does not exist".into());
                    };
                    if node.id == s.id {
                        return Err("sheet hierarchy would cycle".into());
                    }
                    walk = node.parent.unwrap_or(0);
                }
            }
            if s.entry.is_some() && s.parent.is_none() {
                return Err("sheet entry needs a parent page".into());
            }
            if let Some(entry) = s.entry
                && !entry.valid()
            {
                return Err("sheet entry position is out of range".into());
            }
        }
        if self.ids().count() > MAX_OBJECTS {
            return Err("project object limit reached (16384)".into());
        }
        let mut ids = BTreeSet::new();
        for id in self.ids() {
            if id == 0 || id > u32::MAX as u64 || !ids.insert(id) {
                return Err("duplicate or out-of-range object ID".into());
            }
        }
        if self.board.tracks.len()
            + self
                .board
                .footprints
                .iter()
                .map(|f| f.pads.len())
                .sum::<usize>()
            > 32768
        {
            return Err("copper item limit reached (32768)".into());
        }
        let nets: BTreeSet<_> = self.nets.iter().map(|n| n.id).collect();
        let mut names = BTreeSet::new();
        for n in &self.nets {
            if n.name.is_empty() || n.name.len() > 128 || (!n.private && !names.insert(&n.name)) {
                return Err("invalid or duplicate net name".into());
            }
            if n.private && !self.net_allows_private(n.id) {
                return Err(
                    "a net carrying a power or global symbol, port or power rail name cannot be private"
                        .into(),
                );
            }
            if n.target_length
                .is_some_and(|t| !t.is_finite() || t <= 0.0 || t > 100_000.0)
                || n.length_tolerance
                    .is_some_and(|t| !t.is_finite() || !(0.0..=100_000.0).contains(&t))
                || (n.length_tolerance.is_some() && n.target_length.is_none())
                || n.max_length
                    .is_some_and(|m| !m.is_finite() || m <= 0.0 || m > 10_000.0)
                || n.current
                    .is_some_and(|i| !i.is_finite() || !(0.001..=100.0).contains(&i))
                || n.temperature_rise
                    .is_some_and(|t| !t.is_finite() || !(1.0..=100.0).contains(&t))
            {
                return Err("invalid net length target or tolerance".into());
            }
        }
        if self.net_classes.len() > 64 {
            return Err("net class limit reached (64)".into());
        }
        let mut class_names = BTreeSet::new();
        let mut classified: BTreeSet<Id> = BTreeSet::new();
        for c in &self.net_classes {
            if c.name.is_empty()
                || c.name.len() > 128
                || !class_names.insert(&c.name)
                || c.nets.len() > 256
                || !c.clearance.is_finite()
                || c.clearance <= 0.0
                || c.clearance > 100.0
                || !c.width.is_finite()
                || c.width <= 0.0
                || c.width > 100.0
                || c.min_width
                    .is_some_and(|w| !w.is_finite() || w <= 0.0 || w > 100.0)
                || c.max_width
                    .is_some_and(|w| !w.is_finite() || w <= 0.0 || w > 100.0)
                || c.min_width
                    .zip(c.max_width)
                    .is_some_and(|(min, max)| min > max)
                || c.target_length
                    .is_some_and(|t| !t.is_finite() || t <= 0.0 || t > 10_000.0)
                || c.length_tolerance
                    .is_some_and(|t| !t.is_finite() || !(0.0..=1000.0).contains(&t))
                || (c.length_tolerance.is_some() && c.target_length.is_none())
                || c.max_length
                    .is_some_and(|m| !m.is_finite() || m <= 0.0 || m > 10_000.0)
                || c.max_stub
                    .is_some_and(|s| !s.is_finite() || !(0.0..=100.0).contains(&s))
                || c.max_vias.is_some_and(|v| v > 1024)
                || !profile_tag_valid(&c.profile)
                || c.via_diameter
                    .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 100.0)
                || c.via_drill
                    .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 100.0)
                || c.via_diameter
                    .zip(c.via_drill)
                    .is_some_and(|(d, drill)| drill >= d)
                || c.pair_width
                    .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 100.0)
                || c.pair_gap
                    .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 10.0)
                || c.target_impedance
                    .is_some_and(|z| !z.is_finite() || !(1.0..=2000.0).contains(&z))
                || c.rise_time
                    .is_some_and(|t| !t.is_finite() || !(1.0e-12..=1.0e-3).contains(&t))
                || c.min_radius
                    .is_some_and(|r| !r.is_finite() || !(0.0..=100.0).contains(&r))
                || c.corner_radius
                    .is_some_and(|v| !v.is_finite() || v <= 0.0 || v > 100.0)
            {
                return Err("invalid net class".into());
            }
            for net in &c.nets {
                if !nets.contains(net) || !classified.insert(*net) {
                    return Err("net class membership is invalid".into());
                }
            }
        }
        if self.class_pairs.len() > 64 {
            return Err("a project carries at most 64 class pair clearance rules".into());
        }
        let class_ids: BTreeSet<Id> = self.net_classes.iter().map(|c| c.id).collect();
        let mut class_paired: BTreeSet<(Id, Id)> = BTreeSet::new();
        for r in &self.class_pairs {
            if !r.valid()
                || !class_ids.contains(&r.class_a)
                || !class_ids.contains(&r.class_b)
                || !class_paired.insert(r.key())
            {
                return Err(
                    "class pair rules need known distinct classes, one rule per pair".into(),
                );
            }
        }
        if self.board.rules.as_ref().is_some_and(|r| !r.valid()) {
            return Err("fabrication rules carry invalid minimums".into());
        }
        self.board.layer_connection.validate()?;
        if self.board.pair_rules.len() > 64 {
            return Err("a board carries at most 64 net pair clearance rules".into());
        }
        if self.board.rule_areas.len() > 64 {
            return Err("a board carries at most 64 rule areas".into());
        }
        if self.board.holes.len() > 512 {
            return Err("a board carries at most 512 unplated holes".into());
        }
        for h in &self.board.holes {
            if !h.valid() {
                return Err(
                    "unplated holes need a sane position, a 0.05 to 25 mm drill and, for a slot, two centres at least 0.01 mm apart and at most 50 mm apart"
                        .into(),
                );
            }
            if h.is_slot() {
                let radius = h.diameter / 2.0;
                let board = &self.board;
                let fits = |p: Point| {
                    p.x - radius >= 0.0
                        && p.y - radius >= 0.0
                        && p.x + radius <= board.width
                        && p.y + radius <= board.height
                };
                if !fits(h.start()) || !fits(h.finish()) {
                    return Err("a slot must fit inside the board".into());
                }
            }
        }
        if self.board.datums.len() > Datum::MAX {
            return Err("a board carries at most 64 datums".into());
        }
        for (i, d) in self.board.datums.iter().enumerate() {
            if !Datum::name_valid(&d.name) || !d.position.valid() {
                return Err(
                    "datum names are 1 to 32 letters, digits, underscores or hyphens".into(),
                );
            }
            if self.board.datums[..i]
                .iter()
                .any(|o| o.name.eq_ignore_ascii_case(&d.name))
            {
                return Err("datum names must be unique".into());
            }
            if d.hole
                .is_some_and(|h| !self.board.holes.iter().any(|x| x.id == h))
            {
                return Err("a datum names a hole that does not exist".into());
            }
            if !self.board_contains(self.datum_position(d)) {
                return Err("a datum must lie inside the board".into());
            }
        }
        if let Some(ref enc) = self.board.enclosure {
            if !enc.valid() {
                return Err("enclosure settings are out of range".into());
            }
            if !enc.file.is_empty() && !self.files.iter().any(|f| f.name == enc.file) {
                return Err("the enclosure attachment is missing from the project".into());
            }
        }
        if self.board.fiducials.len() > 128 {
            return Err("a board carries at most 128 fiducial marks".into());
        }
        for f in &self.board.fiducials {
            if !f.valid() {
                return Err("fiducial marks need a sane position and a 0.2 to 10 mm disc".into());
            }
        }
        if self.board.netties.len() > 128 {
            return Err("a board carries at most 128 net ties".into());
        }
        for t in &self.board.netties {
            if !t.valid() || !nets.contains(&t.net_a) || !nets.contains(&t.net_b) {
                return Err("net ties bridge two known nets with sane 0.3 to 20 mm pads".into());
            }
        }
        if self.board.diff_pairs.len() > 64 {
            return Err("a board carries at most 64 differential pairs".into());
        }
        let mut pair_names: BTreeSet<&str> = BTreeSet::new();
        for d in &self.board.diff_pairs {
            if !d.valid()
                || !nets.contains(&d.net_p)
                || !nets.contains(&d.net_n)
                || !pair_names.insert(d.name.as_str())
                || !profile_tag_valid(&d.profile)
            {
                return Err(
                    "differential pairs name two known nets with a unique name and a 0.02 to 10 mm gap"
                        .into(),
                );
            }
        }
        if self.board.length_groups.len() > 64 {
            return Err("a board carries at most 64 length-match groups".into());
        }
        let mut group_names: BTreeSet<&str> = BTreeSet::new();
        for g in &self.board.length_groups {
            if !g.valid()
                || g.nets.iter().any(|n| !nets.contains(n))
                || !group_names.insert(g.name.as_str())
            {
                return Err(
                    "length-match groups name two to 32 known nets with a unique name and a 0 to 100 mm tolerance"
                        .into(),
                );
            }
        }
        for r in &self.board.rule_areas {
            if !r.valid()
                || r.net.is_some_and(|n| !nets.contains(&n))
                || !profile_tag_valid(&r.profile)
                || r.footprint_ref
                    .as_ref()
                    .is_some_and(|reference| self.component_by_reference(reference).is_none())
            {
                return Err(
                    "rule areas need a valid rectangle, a sane gap, a known net and footprint reference"
                        .into(),
                );
            }
        }
        if self.board.user_layers.len() > 32 {
            return Err("a board carries at most 32 drawn layers".into());
        }
        let mut art_names: BTreeSet<&str> = BTreeSet::new();
        for l in &self.board.user_layers {
            if !l.valid() || !art_names.insert(l.name.as_str()) {
                return Err("drawn layers need a unique name and sane figures".into());
            }
        }
        if let Some(c) = &self.board.conformal_coat_keepout
            && (!c.valid() || !self.board.user_layers.iter().any(|l| l.id == c.layer))
        {
            return Err(
                "conformal coat keep-out needs a known drawn layer, plot name, side and polarity"
                    .into(),
            );
        }
        let mut paired: BTreeSet<(Id, Id)> = BTreeSet::new();
        for r in &self.board.pair_rules {
            let key = (r.a.min(r.b), r.a.max(r.b));
            if !r.valid()
                || !nets.contains(&r.a)
                || !nets.contains(&r.b)
                || !paired.insert(key)
                || !profile_tag_valid(&r.profile)
            {
                return Err(
                    "net pair clearance rules need known distinct nets, one rule per pair".into(),
                );
            }
        }
        if self.output_jobs.len() > 16 {
            return Err("a project carries at most 16 output jobs".into());
        }
        let mut job_names = BTreeSet::new();
        for j in &self.output_jobs {
            if !j.valid() || !job_names.insert(&j.name) {
                return Err("output jobs need a unique name and known export kinds".into());
            }
        }
        validate_packages(&self.packages)?;
        if self.package_runs.len() > MAX_PROJECT_PACKAGES * 2 {
            return Err("too many package run records".into());
        }
        if self.artifacts.len() > MAX_ITEMS {
            return Err("artifact limit reached (2048)".into());
        }
        let mut artifact_names = BTreeSet::new();
        let job_name_set: BTreeSet<&str> =
            self.output_jobs.iter().map(|j| j.name.as_str()).collect();
        for a in &self.artifacts {
            if !a.valid() || !artifact_names.insert(&a.name) {
                return Err("artifacts need a unique name, a known kind and valid settings".into());
            }
            if a.job
                .as_ref()
                .is_some_and(|j| !job_name_set.contains(j.as_str()))
            {
                return Err("artifact job label must name an existing output job".into());
            }
            if Artifact::is_placement_job_kind(&a.kind) {
                let machine_id = a.machine.as_ref().ok_or_else(|| {
                    "placement job outputs must name a machine profile on the design".to_string()
                })?;
                let profile = self
                    .machine_profiles
                    .iter()
                    .find(|profile| profile.id == *machine_id)
                    .ok_or_else(|| {
                        format!("placement job output names unknown machine profile {machine_id}")
                    })?;
                if profile.kind != "pick_place" {
                    return Err(
                        "placement job outputs must use a pick and place machine profile".into(),
                    );
                }
            }
        }
        if self.bom_fields.len() > 16 {
            return Err("a bill of materials lists at most 16 properties".into());
        }
        let mut bom_keys = BTreeSet::new();
        for f in &self.bom_fields {
            if !f.valid() || !bom_keys.insert(&f.key) {
                return Err("bill-of-materials fields need unique short keys".into());
            }
        }
        if self.files.len() > 32 {
            return Err("a project attaches at most 32 files".into());
        }
        let mut file_names = BTreeSet::new();
        for f in &self.files {
            if !f.valid() || !file_names.insert(&f.name) {
                return Err("attached files need unique short names and 256 KiB or less".into());
            }
        }
        if self.files.iter().filter(|f| f.is_binary()).count() > MAX_BINARY_ATTACHMENTS {
            return Err("a project attaches at most 8 binary files".into());
        }
        if self.reference_images.len() > 16 {
            return Err("a project holds at most 16 reference images".into());
        }
        for r in &self.reference_images {
            if !r.valid() {
                return Err(
                    "reference images need a view, a position, a scale and an opacity in range"
                        .into(),
                );
            }
            if !self.files.iter().any(|f| f.name == r.file && f.is_binary()) {
                return Err("a reference image points at an attached binary file".into());
            }
        }
        if self.graphic_groups.len() > 256 {
            return Err("a project defines at most 256 graphic groups".into());
        }
        let graphic_ids: BTreeSet<Id> = self.graphics.iter().map(|g| g.id).collect();
        let mut grouped = BTreeSet::new();
        for g in &self.graphic_groups {
            let known = g
                .graphics
                .iter()
                .all(|id| graphic_ids.contains(id) && grouped.insert(*id));
            if !g.valid() || !known {
                return Err(
                    "graphic groups need two to 512 distinct existing graphics, each in at \
                     most one group"
                        .into(),
                );
            }
        }
        if self.object_groups.len() > 256 {
            return Err("a project defines at most 256 object groups".into());
        }
        let mut in_object_group = BTreeSet::new();
        for g in &self.object_groups {
            if !g.valid() || !g.members.iter().all(|id| in_object_group.insert(*id)) {
                return Err(
                    "object groups need two to 512 distinct members, each in at most one group"
                        .into(),
                );
            }
        }
        let locked: BTreeSet<Id> = self.locked_objects.iter().copied().collect();
        if self.locked_objects.len() > 4096 || locked.len() != self.locked_objects.len() {
            return Err("a project locks at most 4096 distinct objects".into());
        }
        if self.meta.len() > 16 {
            return Err("a project records at most 16 metadata entries".into());
        }
        for (key, value) in &self.meta {
            if key.is_empty()
                || key.len() > 32
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                || value.len() > 4096
            {
                return Err(
                    "metadata keys are 1 to 32 lowercase alphanumeric bytes and values fit 4 KiB"
                        .into(),
                );
            }
        }
        if self.variants.len() > 16 {
            return Err("a project defines at most 16 variants".into());
        }
        let mut variant_names = BTreeSet::new();
        for v in &self.variants {
            if !v.valid() || !variant_names.insert(&v.name) {
                return Err(
                    "variants need unique short names, 2048 flags or less and 512 footprint \
                     swaps or less"
                        .into(),
                );
            }
            for id in v.omitted_parts.keys() {
                let Some(c) = self.components.iter().find(|c| c.id == *id) else {
                    return Err("omitted part notes name an unknown component".into());
                };
                if !v.leaves_component_off(c) {
                    return Err("omitted part notes belong on parts this build leaves off".into());
                }
            }
        }
        if self.pin_matrix.len() > 78 {
            return Err("pin matrix overrides cover at most 78 cells".into());
        }
        for (key, level) in &self.pin_matrix {
            let Some((a, b)) = key.split_once('|') else {
                return Err("pin matrix key must name two types".into());
            };
            if a > b || !Self::pin_electrical_type_valid(a) || !Self::pin_electrical_type_valid(b) {
                return Err("pin matrix key must be two sorted recognised types".into());
            }
            if !matches!(level.as_str(), "ok" | "warning" | "error") {
                return Err("pin matrix level must be ok, warning or error".into());
            }
            if level == default_pin_matrix_level(a, b) {
                return Err("pin matrix entry matches the default table".into());
            }
        }
        if self.rule_severity.len() > 64 {
            return Err("severity overrides cover at most 64 check codes".into());
        }
        for (code, severity) in &self.rule_severity {
            if code.is_empty()
                || code.len() > 32
                || !matches!(severity.as_str(), "error" | "warning" | "info" | "off")
            {
                return Err("invalid severity override".into());
            }
        }
        if self.rule_exclusions.len() > 64 {
            return Err("exclusions cover at most 64 check codes".into());
        }
        for (code, ids) in &self.rule_exclusions {
            if code.is_empty() || code.len() > 32 {
                return Err("invalid exclusion check code".into());
            }
            if ids.len() > 256 {
                return Err("a check code excludes at most 256 objects".into());
            }
        }
        if self.companion_rules.len() > 64 {
            return Err("a project carries at most 64 companion rules".into());
        }
        let mut companion_ids = BTreeSet::new();
        for rule in &self.companion_rules {
            if !rule.valid() || !companion_ids.insert(&rule.id) {
                return Err("companion rules need unique ids and bounded fields".into());
            }
            if let (Some(min), Some(max)) = (&rule.value_min, &rule.value_max)
                && (parse_companion_value(min).is_none() || parse_companion_value(max).is_none())
            {
                return Err("companion rule value range must parse".into());
            }
        }
        if self.rule_regions.len() > 64 {
            return Err("region exclusions cover at most 64 check codes".into());
        }
        for (code, regions) in &self.rule_regions {
            if code.is_empty() || code.len() > 32 {
                return Err("invalid region exclusion check code".into());
            }
            if regions.len() > 64 {
                return Err("a check code carries at most 64 regions".into());
            }
            for r in regions {
                if !r.x.is_finite()
                    || !r.y.is_finite()
                    || !r.width.is_finite()
                    || !r.height.is_finite()
                    || r.width <= 0.0
                    || r.height <= 0.0
                    || r.width > 1000.0
                    || r.height > 1000.0
                    || r.x < -1000.0
                    || r.y < -1000.0
                    || r.x + r.width > 1000.0
                    || r.y + r.height > 1000.0
                {
                    return Err("region exclusion rectangle is out of range".into());
                }
            }
        }
        // A sheet instance may repeat the references of its template page, so a
        // reference is unique within its instance, not across the whole design.
        let mut refs = BTreeSet::new();
        for c in &self.components {
            if !c.position.valid()
                || !c.rotation.is_finite()
                || c.rotation.abs() > 360_000.0
                || !refs.insert((&c.reference, c.instance))
                || c.reference.is_empty()
                || c.reference.len() > 64
                || c.value.len() > 256
                || !(is_valid_component_kind(&c.kind) || c.kind == "library")
            {
                return Err(format!(
                    "invalid component {}; allowed kinds: {}",
                    c.reference,
                    allowed_kinds_message()
                ));
            }
            if c.fields.len() > 32 {
                return Err("a component carries at most 32 fields".into());
            }
            c.sourcing.validate()?;
            c.compliance.validate()?;
            let _field_keys: BTreeSet<&str> = BTreeSet::new();
            let mut field_keys: BTreeSet<&str> = BTreeSet::new();
            for f in &c.fields {
                if f.key.is_empty()
                    || f.key.len() > 64
                    || f.value.len() > 256
                    || !field_keys.insert(f.key.as_str())
                {
                    return Err("invalid component field".into());
                }
            }
            if let Some(part_id) = c.part
                && !self.library.parts.iter().any(|p| p.id == part_id)
            {
                return Err("component references an unknown part".into());
            }
            if let Some(symbol) = &c.library_symbol {
                symbol.definition.validate().map_err(|e| e.to_string())?;
                if symbol.unit != 1
                    || symbol.library.len() > 256
                    || !symbol.definition.lossy_unsupported().is_empty()
                {
                    return Err("invalid or unsupported embedded library symbol".into());
                }
                let collapsed = collapse_symbol_pins(&symbol.definition)?;
                if collapsed.len() != c.pins.len() {
                    return Err("component pins do not match embedded symbol definition".into());
                }
                for (expected, actual) in collapsed.iter().zip(c.pins.iter()) {
                    if expected.number != actual.number
                        || expected.name != actual.name
                        || expected.offset != actual.offset
                        || expected.direction != actual.direction
                        || expected.electrical_type != actual.electrical_type
                        || expected.unit != actual.unit
                        || expected.appearances != actual.appearances
                    {
                        return Err("component pins do not match embedded symbol definition".into());
                    }
                }
                let expected = symbol_units(&symbol.definition)?;
                let actual: BTreeSet<_> = std::iter::once(1)
                    .chain(c.units.iter().map(|u| u.unit))
                    .collect();
                if expected != actual
                    || c.units.len() + 1 != actual.len()
                    || c.units.iter().any(|u| {
                        u.unit <= 1
                            || !u.position.valid()
                            || !u.rotation.is_finite()
                            || u.rotation.abs() > 360_000.0
                    })
                {
                    return Err("invalid schematic unit placements".into());
                }
            } else if !c.units.is_empty() || c.pins.iter().any(|p| p.unit != 1) {
                return Err("starter symbols have one unit".into());
            }
            if let Some(footprint) = &c.library_footprint {
                footprint.definition.validate().map_err(|e| e.to_string())?;
                validate_footprint_support(&footprint.definition)?;
                if footprint.library.len() > 256 {
                    return Err("invalid footprint library name".into());
                }
                let pins: BTreeSet<_> = c.pins.iter().map(|p| p.number.as_str()).collect();
                let pads: BTreeSet<_> = footprint
                    .definition
                    .pads
                    .iter()
                    .filter(|p| !p.number.is_empty())
                    .map(|p| p.number.as_str())
                    .collect();
                if pins != pads {
                    return Err("embedded footprint pad numbers do not match symbol pins".into());
                }
            }
            // A part may have no pins at all (hardware, a label-only BOM line).
            if c.pins.len() > MAX_COMPONENT_PINS {
                return Err("invalid pin count".into());
            }
            let mut numbers = BTreeSet::new();
            for p in &c.pins {
                if p.number.is_empty()
                    || p.number.len() > 16
                    || p.name.len() > MAX_PIN_NAME_BYTES
                    || !numbers.insert(&p.number)
                    || !p.offset.valid()
                    || p.direction
                        .is_some_and(|angle| !angle.is_finite() || angle.abs() > 360_000.0)
                    || p.electrical_type.len() > 64
                    || !Self::pin_electrical_type_valid(&p.electrical_type)
                    || p.net.is_some_and(|n| !nets.contains(&n))
                    || p.unit < 1
                    || p.unit > 32
                    || p.appearances.len() > 31
                {
                    return Err("invalid pin or net reference".into());
                }
                let mut appearance_units = BTreeSet::new();
                for app in &p.appearances {
                    if app.unit < 1
                        || app.unit > 32
                        || app.unit == p.unit
                        || !app.offset.valid()
                        || app
                            .direction
                            .is_some_and(|angle| !angle.is_finite() || angle.abs() > 360_000.0)
                        || !appearance_units.insert(app.unit)
                    {
                        return Err("invalid pin or net reference".into());
                    }
                }
            }
        }
        for w in &self.wires {
            if !nets.contains(&w.net)
                || self.pin(&w.from).is_none_or(|p| p.net != Some(w.net))
                || self.pin(&w.to).is_none_or(|p| p.net != Some(w.net))
            {
                return Err("wire has inconsistent pin/net references".into());
            }
        }
        for w in &self.drawn_wires {
            if w.net.is_some_and(|net| !nets.contains(&net)) {
                return Err("drawn wire references an unknown net".into());
            }
            if w.points.len() < 2 || w.points.len() > 256 {
                return Err("drawn wire needs 2–256 vertices".into());
            }
            if !w.points.iter().all(|p| p.valid()) {
                return Err("drawn wire has an out-of-range vertex".into());
            }
            if w.points.windows(2).any(|p| p[0] == p[1]) {
                return Err("drawn wire repeats a vertex".into());
            }
        }
        for g in &self.graphics {
            if g.layer != "schematic" && g.layer != "board" {
                return Err("graphic layer must be schematic or board".into());
            }
            let (min, max) = match Graphic::vertex_rule(&g.shape) {
                Some(rule) => rule,
                None => return Err("unknown graphic shape".into()),
            };
            if g.points.len() < min || g.points.len() > max {
                return Err("graphic has the wrong number of vertices for its shape".into());
            }
            if !g.points.iter().all(|p| p.valid()) {
                return Err("graphic has an out-of-range vertex".into());
            }
            if !positive(g.width) {
                return Err("graphic width, radius or text size must be positive".into());
            }
            if !g.sublayer.is_empty()
                && (g.layer != "board" || !GRAPHIC_SUBLAYERS.contains(&g.sublayer.as_str()))
            {
                return Err("graphic sublayer must be F.SilkS, B.SilkS, F.Mask or B.Mask on a board graphic".into());
            }
            if g.text.len() > 1024 {
                return Err("graphic text is too long".into());
            }
            if (g.shape == "text") == g.text.is_empty() {
                return Err("only text graphics may carry text".into());
            }
            if !g.rotation.is_finite() || g.rotation.abs() > 360_000.0 {
                return Err("invalid graphic rotation".into());
            }
            if g.rotation.abs() > 1e-9 && g.shape != "text" {
                return Err("only text graphics may carry rotation".into());
            }
            if g.shape == "line" && g.points[0] == g.points[1] {
                return Err("line graphic has no length".into());
            }
            if g.shape == "rect"
                && (g.points[0].x == g.points[1].x || g.points[0].y == g.points[1].y)
            {
                return Err("rect graphic has no area".into());
            }
            if g.shape == "arc" && circle_through(g.points[0], g.points[1], g.points[2]).is_none() {
                return Err("arc graphic vertices are collinear".into());
            }
            if g.shape == "circle"
                && g.points[0] == Point::new(g.points[0].x + g.width, g.points[0].y)
            {
                return Err("circle graphic has zero radius".into());
            }
        }
        for l in &self.labels {
            if !Label::KINDS.iter().any(|k| *k == l.kind) {
                return Err("unknown label kind".into());
            }
            if l.kind == "bus" {
                if l.net != 0 || l.text.is_empty() || l.text.len() > 128 {
                    return Err("bus label carries its notation text and no single net".into());
                }
            } else if !self.nets.iter().any(|n| n.id == l.net) {
                return Err("label references an unknown net".into());
            }
            if !l.style.is_empty()
                && (l.kind != "power" || !Label::POWER_STYLES.contains(&l.style.as_str()))
            {
                return Err("only a power symbol takes ground, bar, arrow or negative".into());
            }
            if !l.position.valid() {
                return Err("label position is out of range".into());
            }
            if !l.rotation.is_finite() || l.rotation.abs() > 360_000.0 {
                return Err("invalid label rotation".into());
            }
            if l.kind == "junction" && !junction_on_wire_vertex(self, l.net, l.position) {
                return Err("junction must sit on a vertex of a drawn wire of its net".into());
            }
        }
        for f in &self.no_connects {
            let Some(c) = self.component(f.pin.component) else {
                return Err("no-connect flag references an unknown component".into());
            };
            if !c.pins.iter().any(|p| p.number == f.pin.pin) {
                return Err("no-connect flag references an unknown pin".into());
            }
            if self.wires.iter().any(|w| {
                (w.from.component == f.pin.component && w.from.pin == f.pin.pin)
                    || (w.to.component == f.pin.component && w.to.pin == f.pin.pin)
            }) {
                return Err("no-connect flag conflicts with a connected pin".into());
            }
        }
        let b = &self.board;
        if !positive(b.width)
            || !positive(b.height)
            || !positive(b.thickness)
            || !positive(b.clearance)
            || b.finish.is_empty()
            || b.finish.len() > 64
            || !(1.0..=20.0).contains(&b.er)
            || !b.drill_origin.valid()
            || b.drill_origin.x.abs() > 1000.0
            || b.drill_origin.y.abs() > 1000.0
            || b.layer_records.len() > 32
            || b.layer_records.iter().any(|l| !l.valid())
            || b.machining.as_ref().is_some_and(|m| !m.valid())
        {
            return Err("invalid board dimensions/rules".into());
        }
        let copper_rows: Vec<_> = self.copper_layer_records().collect();
        if copper_rows.len() > MAX_COPPER_LAYERS as usize {
            return Err(format!(
                "a board defines at most {MAX_COPPER_LAYERS} copper layers"
            ));
        }
        for rec in &self.board.layer_records {
            if let Some(link) = &rec.linked_copper
                && !copper_rows.iter().any(|c| &c.name == link)
            {
                return Err("a linked copper layer must name a copper row".into());
            }
        }
        let mut copper_names = BTreeSet::new();
        for rec in &copper_rows {
            if !copper_names.insert(rec.name.as_str()) {
                return Err("copper layer names must be unique".into());
            }
        }
        let copper_count = self.copper_layer_count();
        if copper_count == 0 || copper_count > MAX_COPPER_LAYERS {
            return Err(format!(
                "copper layer count must be 1 to {MAX_COPPER_LAYERS}"
            ));
        }
        if b.copper_layer_roles.len() > copper_count as usize {
            return Err("copper layer roles exceed the copper layer count".into());
        }
        for (i, role) in b.copper_layer_roles.iter().enumerate() {
            let Some(role) = role else {
                continue;
            };
            if !COPPER_LAYER_PLANE_ROLES.contains(&role.as_str()) {
                return Err("copper layer role must be signal, ground or power".into());
            }
            let layer = Layer::from_index(i as u8)?;
            if !self.is_inner_copper_layer(layer) {
                return Err("copper layer role applies only to inner layers".into());
            }
        }
        for t in &b.tracks {
            if !self.copper_layer_valid(t.layer) {
                return Err(format!(
                    "track {} sits on copper index {} but the board has {copper_count} copper layers",
                    t.id,
                    t.layer.index()
                ));
            }
        }
        for z in &b.zones {
            if !self.copper_layer_valid(z.layer) {
                return Err(format!(
                    "zone {} sits on copper index {} but the board has {copper_count} copper layers",
                    z.id,
                    z.layer.index()
                ));
            }
        }
        for t in &b.texts {
            if !self.copper_layer_valid(t.layer) {
                return Err(format!(
                    "board text {} sits on copper index {} but the board has {copper_count} copper layers",
                    t.id,
                    t.layer.index()
                ));
            }
        }
        for f in &b.fiducials {
            if !self.copper_layer_valid(f.layer) {
                return Err(format!(
                    "fiducial {} sits on copper index {} but the board has {copper_count} copper layers",
                    f.id,
                    f.layer.index()
                ));
            }
        }
        for a in &b.rule_areas {
            if let Some(l) = a.layer
                && !self.copper_layer_valid(l)
            {
                return Err(format!(
                    "rule area {} filters copper index {} but the board has {copper_count} copper layers",
                    a.id,
                    l.index()
                ));
            }
        }
        if let Some(points) = &b.outline {
            let distinct: BTreeSet<(u64, u64)> = points
                .iter()
                .map(|p| (p.x.to_bits(), p.y.to_bits()))
                .collect();
            let (lo, hi) = outline_extent(points, &b.outline_arcs).unwrap_or_default();
            let inside = points.iter().all(|p| p.valid())
                && lo.x >= -1e-6
                && hi.x <= b.width + 1e-6
                && lo.y >= -1e-6
                && hi.y <= b.height + 1e-6;
            if points.len() < 3
                || points.len() > 64
                || distinct.len() != points.len()
                || !inside
                || outline_area(points) < 0.01
            {
                return Err(
                    "a board outline needs 3 to 64 distinct vertices inside the board".into(),
                );
            }
            validate_outline_arcs(points, &b.outline_arcs)?;
        } else if !b.outline_arcs.is_empty() {
            return Err("outline arcs need an outline".into());
        }
        for (key, shape) in &b.layer_shapes {
            let canonical = b
                .resolve_copper_index(key)
                .map(|i| b.copper_key(i))
                .map_err(|_| format!("a layer shape names {key:?}, which is not a copper layer"))?;
            let (lo, hi) = outline_extent(&shape.outline, &shape.arcs).unwrap_or_default();
            if canonical != *key
                || shape.outline.len() < 3
                || shape.outline.len() > 64
                || !shape.outline.iter().all(|p| p.valid())
                || outline_area(&shape.outline) < 0.01
                || lo.x < -1e-6
                || lo.y < -1e-6
                || hi.x > b.width + 1e-6
                || hi.y > b.height + 1e-6
            {
                return Err(format!(
                    "the shape of layer {key} needs 3 to 64 valid vertices inside the board extent"
                ));
            }
            validate_outline_arcs(&shape.outline, &shape.arcs)?;
        }
        let mut placed = BTreeSet::new();
        for f in &b.footprints {
            if self.component(f.component).is_none()
                || !placed.insert(f.component)
                || !f.position.valid()
                || !f.rotation.is_finite()
                || f.rotation.abs() > 360_000.0
                || f.pads.is_empty()
                || f.pads.len() > 256
            {
                return Err("invalid footprint".into());
            }
            if let Some(library) = self
                .component(f.component)
                .and_then(|c| c.library_footprint.as_ref())
            {
                if f.pads.len() != library.definition.pads.len()
                    || f.pads.iter().any(|p| {
                        p.geometry.is_none()
                            || (p.diameter
                                - p.geometry
                                    .as_ref()
                                    .map(|g| g.size.x.min(g.size.y))
                                    .unwrap_or(0.0))
                            .abs()
                                > 1e-6
                    })
                {
                    return Err("placed footprint pads must retain embedded geometry".into());
                }
            } else if self
                .component(f.component)
                .is_some_and(|c| c.library_symbol.is_some())
            {
                return Err(
                    "library symbol requires an assigned footprint before PCB placement".into(),
                );
            }
            for p in &f.pads {
                let unplated = p
                    .geometry
                    .as_ref()
                    .is_some_and(|g| g.pad_type == "unplated");
                if unplated {
                    if p.net.is_some() {
                        return Err("unplated footprint pad cannot carry a net".into());
                    }
                    if !p.offset.valid()
                        || !p.diameter.is_finite()
                        || p.diameter < 0.0
                        || p.net.is_some_and(|n| !nets.contains(&n))
                    {
                        return Err("invalid pad or stale pad net; sync the PCB".into());
                    }
                } else if p.number.is_empty()
                    || !p.offset.valid()
                    || !positive(p.diameter)
                    || p.net.is_some_and(|n| !nets.contains(&n))
                    || self.component(f.component).is_none_or(|c| {
                        !c.pins
                            .iter()
                            .any(|pin| pin.number == p.number && pin.net == p.net)
                    })
                {
                    return Err("invalid pad or stale pad net; sync the PCB".into());
                }
                if let Some(geometry) = &p.geometry {
                    if geometry.position != p.offset
                        || geometry.number != p.number
                        || (!unplated && (!positive(geometry.size.x) || !positive(geometry.size.y)))
                        || (unplated
                            && (geometry.size.x < 0.0
                                || geometry.size.y < 0.0
                                || !geometry.size.x.is_finite()
                                || !geometry.size.y.is_finite()))
                    {
                        return Err("pad geometry does not match imported footprint".into());
                    }
                    let definition = self
                        .component(f.component)
                        .and_then(|c| c.library_footprint.as_ref())
                        .ok_or("pad geometry requires an embedded footprint definition")?;
                    if !definition.definition.pads.iter().any(|source| {
                        source == geometry
                            || (f.board_side() == Layer::Back
                                && geometry == &mirrored_pad_for_bottom(source))
                    }) {
                        return Err("pad geometry is not present in embedded definition".into());
                    }
                }
            }
        }
        for t in &b.tracks {
            if !nets.contains(&t.net)
                || !t.start.valid()
                || !t.end.valid()
                || !positive(t.width)
                || t.start.distance(t.end) < 1e-6
                || t.arc.is_some_and(|m| !m.valid())
                || t.arc
                    .is_some_and(|m| pcbcraft_geom::arc_through(t.start, m, t.end).is_none())
            {
                return Err("invalid track geometry or net".into());
            }
        }
        for v in &b.vias {
            // Net 0 is a via that no net owns yet; the checks report it.
            if (v.net != 0 && !nets.contains(&v.net))
                || !v.position.valid()
                || !positive(v.diameter)
                || v.diameter > 100.0
                || v.drill < 0.0
                || v.drill >= v.diameter
            {
                return Err("invalid via geometry or net".into());
            }
            let count = self.copper_layer_count();
            let (a, b) = self.via_span(v);
            if (v.from_layer.is_some() || v.to_layer.is_some())
                && (a.index() >= count || b.index() >= count || a.index() >= b.index())
            {
                return Err("via span must run from an upper to a lower copper layer".into());
            }
            if v.drill <= 0.0
                && [v.covering, v.covering_bottom]
                    .into_iter()
                    .flatten()
                    .any(|c| c != ViaCovering::Open)
            {
                return Err(
                    "a via without a drilled hole cannot be tented, plugged or filled".into(),
                );
            }
        }
        for z in &b.zones {
            if !nets.contains(&z.net) {
                return Err("zone references an unknown net".into());
            }
            validate_closed_outline(&z.outline)?;
            for cut in &z.cutouts {
                validate_closed_outline(cut)?;
            }
            if let Some(kind) = &z.kind
                && (kind.is_empty() || kind.len() > 32)
            {
                return Err("zone kind must be 1 to 32 characters".into());
            }
            if let Some(pour) = &z.pour
                && !pour.valid()
            {
                return Err(
                    "zone pour settings need a 0.05 to 2 mm relief gap, a 0.05 to 5 mm spoke, two or four spokes and a bounded minimum width"
                        .into(),
                );
            }
        }
        for c in &b.cutouts {
            c.check(b.width, b.height)?;
        }
        if b.texts.len() > 256 {
            return Err("a board carries at most 256 text labels".into());
        }
        for t in &b.texts {
            if t.text.is_empty()
                || t.text.len() > 128
                || !t.position.valid()
                || !t.size.is_finite()
                || t.size < 0.1
                || t.size > 50.0
                || !t.rotation.is_finite()
                || t.rotation.abs() > 360_000.0
            {
                return Err("board text must be 1 to 128 bytes with a finite position and a size between 0.1 and 50 mm".into());
            }
            if let Some(bound) = t.component
                && self.component(bound).is_none()
            {
                return Err("board text is bound to an unknown component".into());
            }
        }
        let mut preserved_bytes = b.preserved.byte_len();
        for f in &b.footprints {
            if !f.preserved.valid() {
                return Err("footprint preserved data exceeds limits".into());
            }
            preserved_bytes += f.preserved.byte_len();
        }
        for t in &b.tracks {
            if !t.preserved.valid() {
                return Err("track preserved data exceeds limits".into());
            }
            preserved_bytes += t.preserved.byte_len();
        }
        for v in &b.vias {
            if !v.preserved.valid() {
                return Err("via preserved data exceeds limits".into());
            }
            preserved_bytes += v.preserved.byte_len();
        }
        for z in &b.zones {
            if !z.preserved.valid() {
                return Err("zone preserved data exceeds limits".into());
            }
            preserved_bytes += z.preserved.byte_len();
        }
        if !b.preserved.valid() || preserved_bytes > MAX_PRESERVED_PROJECT_BYTES {
            return Err("board preserved data exceeds project limits".into());
        }
        Ok(())
    }
}

/// Collects schematic unit numbers used by a library symbol.
///
/// # Rules
/// - Only pins and graphics with `body_style` 0 or 1 count. A pin with unit 0 counts as unit 1. Graphics with unit 0 are skipped.
/// - Unit 1 must be present. Units are 1 to 32, and there are at most 32 of them.
///
/// # Dependencies
/// - crates/library/src/lib.rs
pub fn symbol_units(def: &pcbcraft_library::SymbolDefinition) -> Result<BTreeSet<u32>, String> {
    let units: BTreeSet<_> = def
        .pins
        .iter()
        .filter(|p| p.body_style <= 1)
        .map(|p| p.unit.max(1))
        .chain(
            def.graphics
                .iter()
                .filter(|g| g.body_style <= 1 && g.unit > 0)
                .map(|g| g.unit),
        )
        .collect();
    if !units.contains(&1) || units.len() > 32 || units.iter().any(|u| *u > 32) {
        return Err("placement supports 1–32 schematic units, including unit 1".into());
    }
    Ok(units)
}

/// Most pins one placed part may have.
pub const MAX_COMPONENT_PINS: usize = 256;
/// Longest pin name of a placed part. Microcontroller pins list every function they can take.
pub const MAX_PIN_NAME_BYTES: usize = 256;

/// Builds one schematic [`Pin`] row per distinct physical number, storing extra unit
/// copies in [`Pin::appearances`].
pub fn collapse_symbol_pins(
    definition: &pcbcraft_library::SymbolDefinition,
) -> Result<Vec<Pin>, String> {
    let rows: Vec<_> = definition
        .pins
        .iter()
        .filter(|p| p.body_style <= 1)
        .collect();
    if rows.is_empty() {
        return Err("symbol placement requires at least one pin".into());
    }
    let mut pins: Vec<Pin> = Vec::new();
    let mut index: BTreeMap<String, usize> = BTreeMap::new();
    for sp in rows {
        let unit = sp.unit.max(1);
        if let Some(&idx) = index.get(&sp.number) {
            let pin = pins
                .get_mut(idx)
                .ok_or_else(|| "internal pin index".to_string())?;
            if pin.name != sp.name || pin.electrical_type != sp.electrical_type {
                return Err(
                    "symbol placement refuses duplicate pin numbers that disagree on name or electrical type".into(),
                );
            }
            if pin.unit == unit || pin.appearances.iter().any(|a| a.unit == unit) {
                return Err(
                    "symbol placement refuses duplicate pin numbers on the same unit".into(),
                );
            }
            pin.appearances.push(PinAppearance {
                unit,
                offset: sp.position,
                direction: Some(sp.angle),
            });
        } else {
            index.insert(sp.number.clone(), pins.len());
            pins.push(Pin {
                number: sp.number.clone(),
                name: sp.name.clone(),
                offset: sp.position,
                net: None,
                electrical_type: sp.electrical_type.clone(),
                direction: Some(sp.angle),
                unit,
                appearances: vec![],
            });
        }
    }
    if pins.len() > MAX_COMPONENT_PINS {
        return Err(format!(
            "symbol placement supports at most {MAX_COMPONENT_PINS} distinct physical pin numbers"
        ));
    }
    if let Some(long) = pins.iter().find(|p| p.name.len() > MAX_PIN_NAME_BYTES) {
        return Err(format!(
            "the name of pin {} is longer than {MAX_PIN_NAME_BYTES} bytes",
            long.number
        ));
    }
    Ok(pins)
}

/// Places a library symbol as a schematic component with collapsed pins.
///
/// # Rules
/// - Pins collapse first, then the definition validates. Lossy unsupported features refuse placement.
/// - Extra units sit on a 3-column grid from the given origin.
///
/// # Dependencies
/// - crates/library/src/lib.rs
/// - crates/library/src/validation.rs
/// - crates/doc/src/component_kind.rs
pub fn library_component(
    definition: pcbcraft_library::SymbolDefinition,
    library: String,
    id: Id,
    reference: String,
    position: Point,
    value: Option<String>,
) -> Result<Component, String> {
    // Collapse the pins first so a clash between copies of one physical pin is
    // reported as that clash, not as a generic duplicate-pin refusal.
    let pins = collapse_symbol_pins(&definition)?;
    definition.validate().map_err(|e| e.to_string())?;
    let lossy = definition.lossy_unsupported();
    if !lossy.is_empty() {
        return Err(format!(
            "unsupported symbol features: {}",
            lossy
                .iter()
                .map(|n| n.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    let unit_ids = symbol_units(&definition)?;
    if pins.is_empty() {
        return Err("symbol placement requires at least one pin".into());
    }
    let extent = pins
        .iter()
        .map(|p| p.offset)
        .chain(
            definition
                .graphics
                .iter()
                .flat_map(|g| g.primitive.path_points()),
        )
        .fold(Point::new(7.0, 5.0), |m, p| {
            Point::new(m.x.max(p.x.abs()), m.y.max(p.y.abs()))
        });
    let units = unit_ids
        .into_iter()
        .filter(|u| *u > 1)
        .enumerate()
        .map(|(i, unit)| {
            let index = i + 1;
            SymbolUnitPlacement {
                unit,
                position: position.offset(Point::new(
                    (index % 3) as f64 * (extent.x * 2.0 + 10.0),
                    (index / 3) as f64 * (extent.y * 2.0 + 12.0),
                )),
                rotation: 0.0,
            }
        })
        .collect();
    Ok(Component {
        id,
        reference,
        value: value.unwrap_or_else(|| definition.value.clone()),
        kind: assign_kind_from_library(&definition, None),
        position,
        rotation: 0.0,
        pins,
        units,
        fields: vec![],
        sourcing: Default::default(),
        compliance: Default::default(),
        sheet: 0,
        library_symbol: Some(LibrarySymbol {
            library,
            unit: 1,
            definition,
        }),
        library_footprint: None,
        part: None,
        instance: Default::default(),
        prototype: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
    })
}
/// Maximum pads considered by placement support checks; matches
/// `FootprintDefinition::validate` in `pcbcraft-library`.
pub const MAX_SUPPORTED_FOOTPRINT_PADS: usize = 20_000;

/// Checks that a library footprint can be placed on a board.
///
/// # Rules
/// - The definition must pass its own validate, with 1 to [`MAX_SUPPORTED_FOOTPRINT_PADS`] pads.
/// - Edge.Cuts graphics, copper graphics and leftover unsupported primitives are refused.
/// - Numbered front SMD or plated through-hole pads use the supported shapes. Drills sit inside the pad.
/// - Unplated mechanical pads with a drill and no copper layer are accepted, with or without a number.
///
/// # Dependencies
/// - crates/library/src/lib.rs
/// - crates/library/src/validation.rs
pub fn validate_footprint_support(
    definition: &pcbcraft_library::FootprintDefinition,
) -> Result<(), String> {
    definition.validate().map_err(|e| e.to_string())?;
    if definition.graphics.iter().any(|g| match g {
        pcbcraft_library::Graphic::Line { layer, .. }
        | pcbcraft_library::Graphic::Rectangle { layer, .. }
        | pcbcraft_library::Graphic::Circle { layer, .. }
        | pcbcraft_library::Graphic::Arc { layer, .. }
        | pcbcraft_library::Graphic::Polyline { layer, .. }
        | pcbcraft_library::Graphic::Text { layer, .. } => layer == "Edge.Cuts",
    }) {
        return Err("footprint-contained Edge.Cuts require mechanical cut geometry support, which is planned".into());
    }
    if !definition.unsupported.is_empty() {
        return Err(format!(
            "footprint has unsupported primitives: {}",
            definition.unsupported.join(", ")
        ));
    }
    if definition.graphics.iter().any(|g| match g {
        pcbcraft_library::Graphic::Line { layer, .. }
        | pcbcraft_library::Graphic::Rectangle { layer, .. }
        | pcbcraft_library::Graphic::Circle { layer, .. }
        | pcbcraft_library::Graphic::Arc { layer, .. }
        | pcbcraft_library::Graphic::Polyline { layer, .. }
        | pcbcraft_library::Graphic::Text { layer, .. } => layer.ends_with(".Cu"),
    }) {
        return Err("footprint copper graphics require conductive geometry support; use numbered pads instead".into());
    }
    for p in &definition.pads {
        if p.pad_type == "unplated" {
            if matches!(p.shape_kind(), PadShape::Unsupported) {
                return Err("placement supports numbered front SMD or plated through-hole circle/rect/roundrect/oval/chamfered/custom-polygon pads with a drill strictly inside the pad; unnumbered mechanical holes and back SMD placement are planned".into());
            }
            if p.layers
                .iter()
                .any(|l| l.ends_with(".Cu") || l.as_str() == "*.Cu" || l == "F.Cu" || l == "B.Cu")
            {
                return Err("unplated mechanical pad must not include copper layers".into());
            }
            let Some(drill) = &p.drill else {
                return Err("unplated mechanical pad needs a drill".into());
            };
            if drill.size.x.min(drill.size.y) <= 0.0 {
                return Err("unplated mechanical pad needs a positive drill".into());
            }
            let copper_present = p.size.x > 1e-9 && p.size.y > 1e-9;
            if copper_present && !drill_inside_pad(p) {
                return Err("placement supports numbered front SMD or plated through-hole circle/rect/roundrect/oval/chamfered/custom-polygon pads with a drill strictly inside the pad; unnumbered mechanical holes and back SMD placement are planned".into());
            }
            continue;
        }
        let copper_ok = if p.pad_type == "thru_hole" {
            p.layers.iter().any(|l| l == "*.Cu")
                || (p.layers.iter().any(|l| l == "F.Cu") && p.layers.iter().any(|l| l == "B.Cu"))
        } else {
            // A mask-defined surface pad has no copper layer of its own: the
            // mask opening defines the pad.
            let mask_defined = !p.layers.iter().any(|l| l.ends_with(".Cu") || l == "F&B.Cu")
                && p.layers.iter().any(|l| l == "F.Mask");
            (p.layers.iter().any(|l| l == "F.Cu")
                && !p.layers.iter().any(|l| l == "B.Cu" || l == "*.Cu"))
                || mask_defined
        };
        let drill_ok = if p.pad_type == "thru_hole" {
            drill_inside_pad(p)
        } else {
            p.drill.is_none()
        };
        if !["smd", "thru_hole"].contains(&p.pad_type.as_str())
            || matches!(p.shape_kind(), PadShape::Unsupported)
            || (p.shape == "circle" && (p.size.x - p.size.y).abs() > 1e-6)
            || !copper_ok
            || !drill_ok
            || p.number.is_empty()
        {
            return Err("placement supports numbered front SMD or plated through-hole circle/rect/roundrect/oval/chamfered/custom-polygon pads with a drill strictly inside the pad; unnumbered mechanical holes and back SMD placement are planned".into());
        }
    }
    if definition.pads.is_empty() || definition.pads.len() > MAX_SUPPORTED_FOOTPRINT_PADS {
        return Err(format!(
            "imported footprint must have 1 to {MAX_SUPPORTED_FOOTPRINT_PADS} pads"
        ));
    }
    Ok(())
}

fn drill_inside_pad(p: &pcbcraft_library::FootprintPad) -> bool {
    let Some(drill) = &p.drill else { return false };
    // Standard circular/oval holes are capsules. A convex pad contains the
    // whole capsule iff it contains both endpoint discs of that capsule.
    let radius = drill.size.x.min(drill.size.y) / 2.0;
    let half_axis = Point::new(
        (drill.size.x / 2.0 - radius).max(0.0),
        (drill.size.y / 2.0 - radius).max(0.0),
    );
    let ends = [
        drill.offset.offset(half_axis),
        drill.offset.offset(Point::new(-half_axis.x, -half_axis.y)),
    ];
    let corner = match p.shape_kind() {
        PadShape::Circle | PadShape::Oval => p.size.x.min(p.size.y) / 2.0,
        PadShape::RoundRect { ratio } => p.size.x.min(p.size.y) * ratio,
        PadShape::Rect => 0.0,
        PadShape::Chamfered(chamfer) => {
            return capsule_inside_polygon(ends, radius, &chamfered_rect(p.size, chamfer));
        }
        PadShape::Custom { polygon } => return capsule_inside_polygon(ends, radius, polygon),
        PadShape::Unsupported => return false,
    };
    let clearance = |point: Point| {
        let dx = point.x.abs() - (p.size.x / 2.0 - corner);
        let dy = point.y.abs() - (p.size.y / 2.0 - corner);
        -(dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - corner)
    };
    radius > 0.0 && ends.into_iter().all(|end| clearance(end) > radius + 1e-6)
}
/// Exact for any simple polygon: the capsule axis starts inside and stays more
/// than `radius` from every edge.
fn capsule_inside_polygon(ends: [Point; 2], radius: f64, polygon: &[Point]) -> bool {
    let [a, b] = ends;
    radius > 0.0
        && pcbcraft_geom::point_in_polygon(a, polygon)
        && pcbcraft_geom::polygon_edges(polygon)
            .all(|(c, d)| pcbcraft_geom::segment_distance(a, b, c, d) > radius + 1e-6)
}

fn orthogonal_path(a: Point, b: Point, da: Point, db: Point) -> Vec<Point> {
    let vertical_a = da.y.abs() > da.x.abs();
    let vertical_b = db.y.abs() > db.x.abs();
    if vertical_a != vertical_b {
        let outward = |direction: Point, vertical: bool| {
            if vertical {
                Point::new(0.0, if direction.y >= 0.0 { 3.0 } else { -3.0 })
            } else {
                Point::new(if direction.x >= 0.0 { 3.0 } else { -3.0 }, 0.0)
            }
        };
        let start = a.offset(outward(da, vertical_a));
        let end = b.offset(outward(db, vertical_b));
        let bend = if vertical_a {
            Point::new(end.x, start.y)
        } else {
            Point::new(start.x, end.y)
        };
        let mut points = vec![a, start, bend, end, b];
        points.dedup_by(|a, b| a.distance(*b) < 1e-9);
        return points;
    }
    if da.y.abs() > da.x.abs() && db.y.abs() > db.x.abs() {
        return orthogonal_path(
            Point::new(a.y, a.x),
            Point::new(b.y, b.x),
            Point::new(da.y, da.x),
            Point::new(db.y, db.x),
        )
        .into_iter()
        .map(|p| Point::new(p.y, p.x))
        .collect();
    }
    let sa = if da.x >= 0.0 { 1.0 } else { -1.0 };
    let sb = if db.x >= 0.0 { 1.0 } else { -1.0 };
    if sa == sb && (a.y - b.y).abs() > 1e-6 {
        let x = if sa < 0.0 {
            a.x.min(b.x) - 3.0
        } else {
            a.x.max(b.x) + 3.0
        };
        return vec![a, Point::new(x, a.y), Point::new(x, b.y), b];
    }
    if sa != sb && (b.x - a.x) * sa > 0.0 {
        let x = (a.x + b.x) / 2.0;
        return vec![a, Point::new(x, a.y), Point::new(x, b.y), b];
    }
    let start = Point::new(a.x + sa * 3.0, a.y);
    let end = Point::new(b.x + sb * 3.0, b.y);
    let y = a.y.max(b.y) + 8.0;
    vec![
        a,
        start,
        Point::new(start.x, y),
        Point::new(end.x, y),
        end,
        b,
    ]
}

#[cfg(test)]
mod prune_variant_component_refs_tests {
    use super::*;
    use pcbcraft_library::OmittedPartRecord;

    fn sample_note() -> OmittedPartRecord {
        OmittedPartRecord {
            reason: Some("optional".into()),
            first_value: None,
            risk: None,
        }
    }

    fn component_with_id(id: Id) -> Component {
        Component {
            id,
            reference: format!("R{id}"),
            ..Component::default()
        }
    }

    #[test]
    fn live_component_ids_built_once_per_prune_variant_refs_call() -> Result<(), String> {
        PRUNE_VARIANT_LIVE_LOOKUP_BUILDS.with(|c| c.set(0));
        let note = sample_note();
        let mut project = Project {
            components: vec![component_with_id(10), component_with_id(20)],
            variants: vec![
                Variant {
                    name: "A".into(),
                    note: None,
                    dnp: vec![20, 99],
                    omitted_parts: BTreeMap::from([(20, note.clone())]),
                    footprints: vec![],
                },
                Variant {
                    name: "B".into(),
                    note: None,
                    dnp: vec![20, 88],
                    omitted_parts: BTreeMap::new(),
                    footprints: vec![FootprintOverride {
                        component: 88,
                        footprint: "Pkg".into(),
                    }],
                },
            ],
            ..Project::default()
        };
        project.prune_variant_component_refs();
        assert_eq!(PRUNE_VARIANT_LIVE_LOOKUP_BUILDS.with(|c| c.get()), 1);
        assert_eq!(project.variants[0].dnp, vec![20]);
        assert_eq!(project.variants[1].dnp, vec![20]);
        assert!(project.variants[1].footprints.is_empty());
        Ok(())
    }

    #[test]
    fn no_variants_skips_live_component_id_set() -> Result<(), String> {
        PRUNE_VARIANT_LIVE_LOOKUP_BUILDS.with(|c| c.set(0));
        let mut project = Project {
            components: vec![component_with_id(1)],
            ..Project::default()
        };
        project.prune_variant_component_refs();
        assert_eq!(PRUNE_VARIANT_LIVE_LOOKUP_BUILDS.with(|c| c.get()), 0);
        Ok(())
    }

    #[test]
    fn prune_variant_refs_keep_and_drop_behavior_unchanged() -> Result<(), String> {
        let note = sample_note();
        let mut dnp_field_component = component_with_id(20);
        dnp_field_component.fields.push(ComponentField {
            key: "DNP".into(),
            value: "yes".into(),
        });
        let mut project = Project {
            components: vec![
                component_with_id(10),
                dnp_field_component,
                component_with_id(30),
            ],
            variants: vec![Variant {
                name: "build".into(),
                dnp: vec![30, 999],
                footprints: vec![
                    FootprintOverride {
                        component: 999,
                        footprint: "Stale".into(),
                    },
                    FootprintOverride {
                        component: 10,
                        footprint: "Swap".into(),
                    },
                ],
                omitted_parts: BTreeMap::from([
                    (10, note.clone()),
                    (20, note.clone()),
                    (30, note.clone()),
                    (999, note),
                ]),
                note: None,
            }],
            ..Project::default()
        };
        let live = live_component_lookup(&project.components);
        prune_variants_live_component_refs(&mut project.variants, &live);
        let variant = project.variants.first().ok_or("expected one variant")?;
        assert_eq!(variant.dnp, vec![30]);
        assert_eq!(variant.footprints.len(), 1);
        assert_eq!(variant.footprints[0].component, 10);
        assert_eq!(variant.omitted_parts.len(), 2);
        assert!(variant.omitted_parts.contains_key(&20));
        assert!(variant.omitted_parts.contains_key(&30));
        assert!(!variant.omitted_parts.contains_key(&10));
        assert!(!variant.omitted_parts.contains_key(&999));
        Ok(())
    }
}

#[cfg(test)]
mod esd_settings_tests {
    use super::*;

    #[test]
    fn esd_distance_default_is_ten_millimetres() -> Result<(), String> {
        let p = Project::default();
        assert!((p.esd_max_distance_mm - 10.0).abs() < 1e-9);
        p.validate()?;
        Ok(())
    }
}

#[cfg(test)]
mod testpoint_ground_settings_tests {
    use super::*;

    #[test]
    fn testpoint_ground_distance_defaults_to_two_millimetres() -> Result<(), String> {
        let p = Project::default();
        assert!((p.testpoint_ground_distance_mm - 2.0).abs() < 1e-9);
        p.validate()?;
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        assert!(
            !text.contains("testpoint_ground_distance_mm"),
            "the default is not written to the saved file"
        );
        Ok(())
    }
}

#[cfg(test)]
mod bottom_footprint_graphics_tests {
    use super::*;
    use pcbcraft_library::Graphic;

    #[test]
    fn bottom_board_graphic_conversion_is_its_own_inverse() -> Result<(), String> {
        let board = Graphic::Line {
            start: Point::new(2.0, 1.0),
            end: Point::new(3.0, 1.0),
            width: 0.12,
            layer: "B.SilkS".into(),
        };
        let top = top_authored_graphic_from_bottom_board(board.clone());
        let again = top_authored_graphic_from_bottom_board(top.clone());
        assert_eq!(board, again);
        match top {
            Graphic::Line { layer, start, .. } => {
                assert_eq!(layer, "F.SilkS");
                assert!((start.x + 2.0).abs() < 1e-9);
            }
            _ => return Err("expected a line".into()),
        }
        Ok(())
    }
}

#[cfg(test)]
mod stitch_settings_tests {
    use super::*;

    #[test]
    fn stitch_distance_default_is_two_millimetres_and_stays_out_of_the_file() -> Result<(), String>
    {
        let p = Project::default();
        assert!((p.stitch_distance_mm - 2.0).abs() < 1e-9);
        p.validate()?;
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        assert!(
            !text.contains("stitch_distance_mm"),
            "the default is not written to the saved file"
        );
        Ok(())
    }

    #[test]
    fn a_changed_stitch_distance_is_saved_and_loaded_and_an_old_file_gets_the_default()
    -> Result<(), String> {
        let p = Project {
            stitch_distance_mm: 3.5,
            ..Project::default()
        };
        p.validate()?;
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        assert!(text.contains("\"stitch_distance_mm\":3.5"), "{text}");
        let loaded: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert!((loaded.stitch_distance_mm - 3.5).abs() < 1e-9);
        let old = serde_json::to_string(&Project::default()).map_err(|e| e.to_string())?;
        let loaded: Project = serde_json::from_str(&old).map_err(|e| e.to_string())?;
        assert!((loaded.stitch_distance_mm - 2.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn a_stitch_distance_outside_the_range_is_refused() {
        for bad in [0.0, 0.09, 50.1, f64::NAN, f64::INFINITY, -1.0] {
            let p = Project {
                stitch_distance_mm: bad,
                ..Project::default()
            };
            assert_eq!(
                p.validate(),
                Err("stitching distance must be 0.1 to 50 mm".to_string()),
                "{bad}"
            );
        }
        for good in [0.1, 2.0, 50.0] {
            let p = Project {
                stitch_distance_mm: good,
                ..Project::default()
            };
            assert!(p.validate().is_ok(), "{good}");
        }
    }
}

#[cfg(test)]
mod artifact_tests {
    use super::*;

    #[test]
    fn artifact_rejects_unknown_kind_and_oversized_settings() -> Result<(), String> {
        let big = serde_json::Value::String("x".repeat(5000));
        let artifact = Artifact {
            id: 1,
            name: "plot".into(),
            kind: "not_a_kind".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: None,
            path: "out.gbr".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        assert!(!artifact.valid());
        let mut ok = artifact.clone();
        ok.kind = "copper_plot".into();
        assert!(ok.valid());
        ok.settings = big;
        assert!(!ok.valid());
        Ok(())
    }

    #[test]
    fn placement_yy1_artifact_requires_machine_folder_path_and_settings() -> Result<(), String> {
        let base = Artifact {
            id: 1,
            name: "yy1".into(),
            kind: "placement_yy1".into(),
            layers: vec![],
            settings: serde_json::json!({}),
            machine: Some("neoden-yy1".into()),
            path: "yy1/".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: None,
        };
        assert!(base.valid());
        let mut no_machine = base.clone();
        no_machine.machine = None;
        assert!(!no_machine.valid());
        let mut file_path = base.clone();
        file_path.path = "Top.csv".into();
        assert!(!file_path.valid());
        let mut bad_side = base.clone();
        bad_side.settings = serde_json::json!({"side": "wide"});
        assert!(!bad_side.valid());
        Ok(())
    }

    #[test]
    fn migrate_output_jobs_creates_equivalent_artifacts() -> Result<(), String> {
        let mut project = Project::default();
        project.output_jobs.push(OutputJob {
            name: "fab".into(),
            kinds: vec!["gerbers".into(), "bom".into()],
        });
        let mut next = 50_u64;
        project.migrate_output_jobs_to_artifacts(&mut next)?;
        assert_eq!(project.artifacts.len(), 2);
        assert_eq!(project.artifacts[0].kind, "package");
        assert_eq!(project.artifacts[0].path, "gerber/");
        assert_eq!(project.artifacts[0].job.as_deref(), Some("fab"));
        assert_eq!(project.artifacts[1].kind, "bom");
        assert_eq!(project.artifacts[1].name, "fab bom");
        project.validate()?;
        Ok(())
    }

    #[test]
    fn migrate_svg_job_kind_uses_package_not_raster_image() -> Result<(), String> {
        let mut project = Project::default();
        project.output_jobs.push(OutputJob {
            name: "look".into(),
            kinds: vec!["svg".into()],
        });
        let mut next = 50_u64;
        project.migrate_output_jobs_to_artifacts(&mut next)?;
        assert_eq!(project.artifacts.len(), 1);
        assert_eq!(project.artifacts[0].kind, "package");
        assert_eq!(project.artifacts[0].path, "board.svg");
        project.validate()?;
        Ok(())
    }

    #[test]
    fn migrate_pdf_job_kind_uses_package_not_fab_drawing() -> Result<(), String> {
        let mut project = Project::default();
        project.output_jobs.push(OutputJob {
            name: "look".into(),
            kinds: vec!["pdf".into()],
        });
        let mut next = 50_u64;
        project.migrate_output_jobs_to_artifacts(&mut next)?;
        assert_eq!(project.artifacts.len(), 1);
        assert_eq!(project.artifacts[0].kind, "package");
        assert_eq!(project.artifacts[0].path, "board.pdf");
        project.validate()?;
        Ok(())
    }

    #[test]
    fn migrate_legacy_pdf_fab_drawing_record_becomes_package() -> Result<(), String> {
        let mut project = Project::default();
        project.output_jobs.push(OutputJob {
            name: "look".into(),
            kinds: vec!["pdf".into()],
        });
        project.artifacts.push(Artifact {
            id: 1,
            name: "look".into(),
            kind: "fab_drawing".into(),
            layers: vec![],
            settings: serde_json::Value::Object(Default::default()),
            machine: None,
            path: "board.pdf".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: Some("look".into()),
        });
        project.migrate_legacy_pdf_fab_drawing_artifacts();
        assert_eq!(project.artifacts[0].kind, "package");
        project.validate()?;
        Ok(())
    }

    #[test]
    fn migrate_legacy_pdf_fab_drawing_skips_unlinked_and_other_jobs() -> Result<(), String> {
        let mut project = Project::default();
        project.output_jobs.push(OutputJob {
            name: "drawings".into(),
            kinds: vec!["fab_drawing".into()],
        });
        project.artifacts.push(Artifact {
            id: 1,
            name: "fab".into(),
            kind: "fab_drawing".into(),
            layers: vec![],
            settings: serde_json::Value::Object(Default::default()),
            machine: None,
            path: "board.pdf".into(),
            generated_at_revision: None,
            generated_hash: None,
            job: Some("drawings".into()),
        });
        project.migrate_legacy_pdf_fab_drawing_artifacts();
        assert_eq!(project.artifacts[0].kind, "fab_drawing");
        project.artifacts[0].job = None;
        project.migrate_legacy_pdf_fab_drawing_artifacts();
        assert_eq!(project.artifacts[0].kind, "fab_drawing");
        Ok(())
    }
}

#[cfg(test)]
mod drill_tests {
    use super::*;
    #[test]
    fn native_library_unknown_fields_are_rejected_instead_of_discarded() -> Result<(), String> {
        assert!(serde_json::from_value::<ProjectLibrary>(serde_json::json!({"symbols":[],"footprints":[],"license_metadata":"must not disappear"})).is_err());
        let definition = dip()?;
        let mut value = serde_json::to_value(&definition).map_err(|e| e.to_string())?;
        value["license_metadata"] = serde_json::json!("must not disappear");
        assert!(serde_json::from_value::<pcbcraft_library::FootprintDefinition>(value).is_err());
        for field in ["pad", "drill"] {
            let mut value = serde_json::to_value(&definition).map_err(|e| e.to_string())?;
            if field == "pad" {
                value["pads"][0]["unsupported_future_field"] = serde_json::json!(true);
            } else {
                value["pads"][0]["drill"]["unsupported_future_field"] = serde_json::json!(true);
            }
            assert!(
                serde_json::from_value::<pcbcraft_library::FootprintDefinition>(value).is_err()
            );
        }
        let symbol = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/device.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "R")
        .ok_or("missing resistor")?;
        for path in ["root", "pin", "graphic", "graphic-primitive", "point"] {
            let mut value = serde_json::to_value(&symbol).map_err(|e| e.to_string())?;
            match path {
                "root" => value["unsupported_future_field"] = serde_json::json!(true),
                "pin" => value["pins"][0]["unsupported_future_field"] = serde_json::json!(true),
                "point" => {
                    value["pins"][0]["position"]["unsupported_future_field"] =
                        serde_json::json!(true)
                }
                "graphic-primitive" => {
                    value["graphics"][0]["primitive"]["Rectangle"]["unsupported_future_field"] =
                        serde_json::json!(true)
                }
                _ => value["graphics"][0]["unsupported_future_field"] = serde_json::json!(true),
            };
            assert!(serde_json::from_value::<pcbcraft_library::SymbolDefinition>(value).is_err());
        }
        Ok(())
    }
    fn front_smd_circle_pad(number: &str, x: f64, y: f64) -> pcbcraft_library::FootprintPad {
        pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "circle".into(),
            position: Point::new(x, y),
            rotation: 0.0,
            size: Point::new(0.5, 0.5),
            layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    #[test]
    fn hundred_pad_grid_passes_footprint_support_validation() -> Result<(), String> {
        let pads: Vec<_> = (0..100)
            .map(|i| front_smd_circle_pad(&((i + 1).to_string()), (i % 10) as f64, (i / 10) as f64))
            .collect();
        let definition = pcbcraft_library::FootprintDefinition {
            name: "GRID100".into(),
            description: String::new(),
            keywords: String::new(),
            pads,
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        validate_footprint_support(&definition)?;
        Ok(())
    }

    #[test]
    fn copper_graphics_cannot_bypass_pad_connectivity_checks() -> Result<(), String> {
        let mut definition = dip()?;
        validate_footprint_support(&definition)?;
        definition.graphics.push(pcbcraft_library::Graphic::Line {
            start: Point::default(),
            end: Point::new(7.62, 0.0),
            width: 0.3,
            layer: "F.Cu".into(),
        });
        assert!(
            validate_footprint_support(&definition).is_err_and(|e| e.contains("copper graphics"))
        );
        Ok(())
    }
    fn assert_outward(path: &[Point], a: Point, b: Point, da: Point, db: Point) {
        assert!(path.len() >= 3);
        assert_eq!(path.first(), Some(&a));
        assert_eq!(path.last(), Some(&b));
        let first = Point::new(path[1].x - a.x, path[1].y - a.y);
        let last = Point::new(path[path.len() - 2].x - b.x, path[path.len() - 2].y - b.y);
        assert!(
            first.x * da.x + first.y * da.y > 0.0,
            "first leg must leave its pin outward"
        );
        assert!(
            last.x * db.x + last.y * db.y > 0.0,
            "last leg must approach from the outward side"
        );
        assert!(path.windows(2).all(
            |pair| (pair[0].x - pair[1].x).abs() < 1e-8 || (pair[0].y - pair[1].y).abs() < 1e-8
        ));
    }
    #[test]
    fn mixed_pin_orientations_have_outward_stubs_at_both_ends() {
        let a = Point::default();
        let b = Point::new(10.0, 10.0);
        for vertical in [Point::new(0.0, -1.0), Point::new(0.0, 1.0)] {
            for horizontal in [Point::new(-1.0, 0.0), Point::new(1.0, 0.0)] {
                for (da, db) in [(vertical, horizontal), (horizontal, vertical)] {
                    assert_outward(&orthogonal_path(a, b, da, db), a, b, da, db);
                }
            }
        }
    }
    #[test]
    fn wire_path_uses_rotated_secondary_unit_pin_endpoints_and_directions() -> Result<(), String> {
        let definition = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/lm358.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "LM358")
        .ok_or("missing LM358")?;
        let mut c = library_component(
            definition,
            "Amplifier_Operational".into(),
            1,
            "U1".into(),
            Point::new(20.0, 20.0),
            None,
        )?;
        c.units
            .iter_mut()
            .find(|u| u.unit == 2)
            .ok_or("missing unit2")?
            .rotation = 90.0;
        for pin in &mut c.pins {
            if ["5", "1"].contains(&pin.number.as_str()) {
                pin.net = Some(2);
            }
        }
        let mut project = Project::default();
        project.components.push(c);
        project.nets.push(Net {
            id: 2,
            name: "signal".into(),
            ..Default::default()
        });
        let wire = Wire {
            id: 3,
            net: 2,
            from: PinRef {
                component: 1,
                pin: "5".into(),
                unit: None,
            },
            to: PinRef {
                component: 1,
                pin: "1".into(),
                unit: None,
            },
        };
        project.wires.push(wire.clone());
        project.validate()?;
        let a = project
            .pin_position(&wire.from)
            .ok_or("missing first point")?;
        let b = project
            .pin_position(&wire.to)
            .ok_or("missing second point")?;
        assert_outward(
            &project.wire_path(&wire).ok_or("missing path")?,
            a,
            b,
            Point::new(0.0, 1.0),
            Point::new(1.0, 0.0),
        );
        Ok(())
    }

    fn symbol_pin(
        number: &str,
        name: &str,
        unit: u32,
        x: f64,
        y: f64,
        angle: f64,
        electrical_type: &str,
    ) -> pcbcraft_library::SymbolPin {
        pcbcraft_library::SymbolPin {
            number: number.into(),
            name: name.into(),
            position: Point::new(x, y),
            angle,
            length: 2.54,
            electrical_type: electrical_type.into(),
            unit,
            body_style: 1,
            graphical_style: "line".into(),
            visible: true,
        }
    }

    fn dual_unit_common_supply_definition() -> pcbcraft_library::SymbolDefinition {
        pcbcraft_library::SymbolDefinition {
            name: "DualCommon".into(),
            reference: "U".into(),
            value: "DUAL".into(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: vec![
                symbol_pin("1", "A", 1, -5.0, 0.0, 180.0, "passive"),
                symbol_pin("4", "V+", 1, 0.0, -5.0, 90.0, "power_in"),
                symbol_pin("8", "V-", 1, 0.0, 5.0, 270.0, "power_in"),
                symbol_pin("2", "B", 2, -5.0, 0.0, 180.0, "passive"),
                symbol_pin("4", "V+", 2, 0.0, -5.0, 90.0, "power_in"),
                symbol_pin("8", "V-", 2, 0.0, 5.0, 270.0, "power_in"),
            ],
            graphics: vec![],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        }
    }

    #[test]
    fn a_large_chip_with_long_pin_names_is_placed_and_a_larger_one_is_refused() -> Result<(), String>
    {
        let chip = |count: usize, name: usize| pcbcraft_library::SymbolDefinition {
            name: "CHIP".into(),
            reference: "U".into(),
            pins: (1..=count)
                .map(|n| pcbcraft_library::SymbolPin {
                    number: n.to_string(),
                    name: "F".repeat(name),
                    position: Point::new(0.0, n as f64 * 2.54),
                    angle: 0.0,
                    length: 2.54,
                    electrical_type: "bidirectional".into(),
                    unit: 1,
                    body_style: 1,
                    graphical_style: "line".into(),
                    visible: true,
                })
                .collect(),
            value: String::new(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            graphics: Vec::new(),
            extends: None,
            raw_source: String::new(),
            unsupported: Vec::new(),
            retained: Vec::new(),
        };
        assert_eq!(collapse_symbol_pins(&chip(144, 90))?.len(), 144);
        assert_eq!(
            collapse_symbol_pins(&chip(MAX_COMPONENT_PINS, MAX_PIN_NAME_BYTES))?.len(),
            MAX_COMPONENT_PINS
        );
        let many = collapse_symbol_pins(&chip(MAX_COMPONENT_PINS + 1, 4));
        assert!(many.is_err_and(|e| e.contains("at most 256")));
        let long = collapse_symbol_pins(&chip(2, MAX_PIN_NAME_BYTES + 1));
        assert!(long.is_err_and(|e| e.contains("name of pin 1")));
        Ok(())
    }

    #[test]
    fn library_component_accepts_common_power_pins_on_two_units() -> Result<(), String> {
        let definition = dual_unit_common_supply_definition();
        definition.validate().map_err(|e| e.to_string())?;
        let c = library_component(
            definition,
            "test".into(),
            1,
            "U1".into(),
            Point::default(),
            None,
        )?;
        assert_eq!(c.pins.len(), 4, "one row per distinct physical number");
        assert_eq!(c.pins.iter().filter(|p| p.number == "4").count(), 1);
        let supply = c
            .pins
            .iter()
            .find(|p| p.number == "4")
            .ok_or("missing V+")?;
        assert_eq!(supply.appearances.len(), 1);
        assert_eq!(supply.appearances[0].unit, 2);
        Ok(())
    }

    #[test]
    fn library_component_refuses_conflicting_duplicate_pin_numbers() -> Result<(), String> {
        let mut definition = dual_unit_common_supply_definition();
        definition
            .pins
            .push(symbol_pin("4", "WRONG", 2, 1.0, 1.0, 0.0, "passive"));
        assert!(
            library_component(
                definition,
                "test".into(),
                2,
                "U2".into(),
                Point::default(),
                None,
            )
            .is_err_and(|e| e.contains("disagree on name or electrical type"))
        );
        Ok(())
    }

    #[test]
    fn schematic_views_show_common_pin_on_each_listed_unit() -> Result<(), String> {
        let definition = dual_unit_common_supply_definition();
        let c = library_component(
            definition,
            "test".into(),
            1,
            "U1".into(),
            Point::new(10.0, 10.0),
            None,
        )?;
        let views = c.schematic_views();
        assert_eq!(views.len(), 2);
        for view in &views {
            assert!(
                view.pins.iter().any(|p| p.number == "4"),
                "each unit view draws the shared supply pin"
            );
            assert!(
                view.pins.iter().any(|p| p.number == "8"),
                "each unit view draws the shared return pin"
            );
        }
        Ok(())
    }

    #[test]
    fn wire_path_honors_pin_ref_unit_for_common_pin() -> Result<(), String> {
        let definition = dual_unit_common_supply_definition();
        let mut c = library_component(
            definition,
            "test".into(),
            1,
            "U1".into(),
            Point::new(20.0, 20.0),
            None,
        )?;
        c.units
            .iter_mut()
            .find(|u| u.unit == 2)
            .ok_or("missing unit 2")?
            .position = Point::new(60.0, 20.0);
        for pin in &mut c.pins {
            if pin.number == "8" || pin.number == "1" {
                pin.net = Some(3);
            }
        }
        let mut project = Project::default();
        project.components.push(c);
        project.nets.push(Net {
            id: 3,
            name: "GND".into(),
            ..Default::default()
        });
        let wire = Wire {
            id: 4,
            net: 3,
            from: PinRef {
                component: 1,
                pin: "8".into(),
                unit: Some(2),
            },
            to: PinRef {
                component: 1,
                pin: "1".into(),
                unit: None,
            },
        };
        project.wires.push(wire.clone());
        project.validate()?;
        let primary = project
            .component(1)
            .ok_or("missing component")?
            .pin_world_position("8", None)
            .ok_or("missing primary V-")?;
        let unit_two = project
            .pin_position(&wire.from)
            .ok_or("missing unit-two V-")?;
        assert!(
            (unit_two.x - primary.x).abs() > 1.0,
            "the wire should leave the unit-two copy, not the primary"
        );
        assert!(
            project.wire_path(&wire).is_some(),
            "rubber-band geometry should resolve for a unit-specific endpoint"
        );
        Ok(())
    }

    fn dip() -> Result<pcbcraft_library::FootprintDefinition, String> {
        pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/DIP-8_W7.62mm.kicad_mod"
        ))
        .map_err(|e| e.to_string())
    }
    #[test]
    fn real_dip_and_valid_offset_slots_fit_actual_pad_shapes() -> Result<(), String> {
        let mut definition = dip()?;
        validate_footprint_support(&definition)?;
        let p = &mut definition.pads[0];
        p.shape = "oval".into();
        p.size = Point::new(4.0, 2.0);
        p.roundrect_ratio = None;
        p.drill = Some(pcbcraft_library::Drill {
            size: Point::new(1.6, 0.6),
            offset: Point::new(0.3, 0.2),
        });
        validate_footprint_support(&definition)?;
        let p = &mut definition.pads[0];
        p.shape = "circle".into();
        p.size = Point::new(2.0, 2.0);
        p.drill = Some(pcbcraft_library::Drill {
            size: Point::new(1.4, 0.2),
            offset: Point::new(0.1, 0.1),
        });
        validate_footprint_support(&definition)?;
        Ok(())
    }
    #[test]
    fn diagonal_holes_cannot_escape_circle_oval_or_rounded_corners() -> Result<(), String> {
        for (shape, size, ratio, drill_size, offset) in [
            (
                "circle",
                Point::new(2.0, 2.0),
                None,
                Point::new(0.5, 0.5),
                Point::new(0.6, 0.6),
            ),
            (
                "oval",
                Point::new(4.0, 2.0),
                None,
                Point::new(0.5, 0.5),
                Point::new(1.6, 0.6),
            ),
            (
                "roundrect",
                Point::new(2.0, 2.0),
                Some(0.25),
                Point::new(0.2, 0.2),
                Point::new(0.86, 0.86),
            ),
        ] {
            let mut definition = dip()?;
            let p = &mut definition.pads[0];
            p.shape = shape.into();
            p.size = size;
            p.roundrect_ratio = ratio;
            p.drill = Some(pcbcraft_library::Drill {
                size: drill_size,
                offset,
            });
            assert!(
                validate_footprint_support(&definition).is_err(),
                "{shape} must reject drill escaping its actual outline"
            );
        }
        let mut definition = dip()?;
        let p = &mut definition.pads[0];
        p.shape = "rect".into();
        p.size = Point::new(2.0, 2.0);
        p.roundrect_ratio = None;
        p.drill = Some(pcbcraft_library::Drill {
            size: Point::new(0.5, 0.5),
            offset: Point::new(0.6, 0.6),
        });
        validate_footprint_support(&definition)?;
        Ok(())
    }

    #[test]
    fn default_pin_matrix_is_symmetric_and_covers_the_vocabulary() -> Result<(), String> {
        for a in PIN_ELECTRICAL_TYPES {
            for b in PIN_ELECTRICAL_TYPES {
                assert_eq!(
                    default_pin_matrix_level(a, b),
                    default_pin_matrix_level(b, a),
                    "{a}|{b} must be symmetric"
                );
            }
        }
        for a in PIN_ELECTRICAL_TYPES {
            for b in PIN_ELECTRICAL_TYPES {
                let _ = default_pin_matrix_level(a, b);
            }
        }
        Ok(())
    }

    #[test]
    fn rule_area_forbid_and_footprint_reference_round_trip() -> Result<(), String> {
        let mut p = Project::default();
        p.components.push(Component {
            id: 1,
            reference: "Y1".into(),
            value: "16 MHz".into(),
            kind: "crystal".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            part: None,
            fields: vec![],
            sourcing: Default::default(),
            compliance: Default::default(),
            sheet: 0,
            instance: Default::default(),
            prototype: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
        });
        p.board.rule_areas.push(RuleArea {
            id: 2,
            name: Some("guard".into()),
            net: None,
            layer: Some(Layer::Front),
            clearance: 0.2,
            keepout: None,
            max_height: None,
            region: RuleRegion {
                x: -2.0,
                y: -2.0,
                width: 4.0,
                height: 4.0,
            },
            profile: None,
            forbid: Some(RuleForbid::AllCopper),
            footprint_ref: Some("Y1".into()),
        });
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        let back: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back.board.rule_areas.len(), 1);
        assert_eq!(back.board.rule_areas[0].forbid, Some(RuleForbid::AllCopper));
        assert_eq!(
            back.board.rule_areas[0].footprint_ref.as_deref(),
            Some("Y1")
        );
        let plain = serde_json::to_string(&Project::default()).map_err(|e| e.to_string())?;
        let empty: Project = serde_json::from_str(&plain).map_err(|e| e.to_string())?;
        assert!(
            empty.board.rule_areas.is_empty(),
            "older saves without keepout fields still load"
        );
        Ok(())
    }

    #[test]
    fn checks_written_by_the_designer_survive_a_save_and_reload() -> Result<(), String> {
        let mut p = Project::default();
        p.custom_checks.push(CustomCheck {
            id: 7,
            name: "keep it small".into(),
            measure: "part count above".into(),
            limit: 5.0,
            severity: "warning".into(),
        });
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        let back: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back.custom_checks, p.custom_checks, "the check travels");
        let plain = serde_json::to_string(&Project::default()).map_err(|e| e.to_string())?;
        let old: Project = serde_json::from_str(&plain).map_err(|e| e.to_string())?;
        assert!(
            old.custom_checks.is_empty(),
            "designs saved before this feature load with none"
        );
        Ok(())
    }

    #[test]
    fn a_set_name_on_a_library_part_survives_a_save() -> Result<(), String> {
        let def = pcbcraft_library::SymbolDefinition {
            name: "SetR".into(),
            reference: "R".into(),
            value: "10k".into(),
            description: "thin film".into(),
            keywords: "resistor".into(),
            footprint: String::new(),
            set: "Power bits".into(),
            pins: vec![],
            graphics: vec![],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        let text = serde_json::to_string(&def).map_err(|e| e.to_string())?;
        assert!(text.contains("Power bits"), "the set travels in the file");
        let back: pcbcraft_library::SymbolDefinition =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back.set, "Power bits", "and reads back intact");
        let plain = text.replace("\"set\":\"Power bits\",", "");
        let old: pcbcraft_library::SymbolDefinition =
            serde_json::from_str(&plain).map_err(|e| e.to_string())?;
        assert_eq!(
            old.set, "",
            "parts saved before sets existed load with no set"
        );
        Ok(())
    }
    #[test]
    fn chamfered_and_custom_through_hole_pads_keep_their_drill_inside_real_copper()
    -> Result<(), String> {
        let mut definition = dip()?;
        let p = &mut definition.pads[0];
        p.shape = "chamfered".into();
        p.size = Point::new(2.0, 2.0);
        p.roundrect_ratio = None;
        p.chamfer = Some(pcbcraft_library::PadChamfer {
            ratio: 0.5,
            corners: pcbcraft_library::ChamferCorners::ALL,
        });
        p.drill = Some(pcbcraft_library::Drill {
            size: Point::new(0.8, 0.8),
            offset: Point::default(),
        });
        validate_footprint_support(&definition)?;
        // Inside the square, but beyond the bottom-right cut.
        if let Some(d) = definition.pads[0].drill.as_mut() {
            d.size = Point::new(0.3, 0.3);
            d.offset = Point::new(0.6, 0.6);
        }
        assert!(validate_footprint_support(&definition).is_err());
        let p = &mut definition.pads[0];
        p.shape = "custom".into();
        p.chamfer = None;
        p.size = Point::new(0.4, 0.4);
        p.polygon = vec![
            Point::new(-1.0, -1.0),
            Point::new(0.3, -1.0),
            Point::new(0.3, -0.3),
            Point::new(1.0, -0.3),
            Point::new(1.0, 1.0),
            Point::new(-1.0, 1.0),
        ];
        // A notched pad: a hole centred in its notch has no copper around it.
        p.drill = Some(pcbcraft_library::Drill {
            size: Point::new(0.3, 0.3),
            offset: Point::new(0.65, -0.65),
        });
        assert!(validate_footprint_support(&definition).is_err());
        if let Some(d) = definition.pads[0].drill.as_mut() {
            d.offset = Point::new(-0.5, 0.5);
        }
        validate_footprint_support(&definition)?;
        let pad = Pad {
            number: "1".into(),
            offset: Point::default(),
            diameter: 0.4,
            net: None,
            geometry: Some(definition.pads[0].clone()),
            castellated: None,
        };
        assert!(!pad.outline_is_convex());
        assert_eq!(pad.outline_points().len(), 7);
        assert!((pad.bounding_radius() - 2.0_f64.sqrt()).abs() < 1e-12);
        Ok(())
    }
    #[test]
    fn two_layer_default_stackup_maps_legacy_names() -> Result<(), String> {
        let p = Project::default();
        assert_eq!(p.copper_layer_count(), 2);
        assert_eq!(p.resolve_copper_layer("F.Cu")?, Layer::Front);
        assert_eq!(p.resolve_copper_layer("B.Cu")?, Layer::Back);
        let track = Track {
            id: 1,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
            width: 0.2,
            layer: Layer::Front,
            arc: None,
            preserved: PreservedSource::default(),
        };
        let json = serde_json::to_string(&track.layer).map_err(|e| e.to_string())?;
        assert_eq!(json, "\"F.Cu\"");
        let back: Layer = serde_json::from_str("\"B.Cu\"").map_err(|e| e.to_string())?;
        assert_eq!(back, Layer::Back);
        Ok(())
    }
    #[test]
    fn layer_key_names_every_layer_so_it_reads_back_to_the_same_index() -> Result<(), String> {
        let mut p = Project::default();
        for count in [2usize, 4, 6] {
            p.board.layer_records = (0..count)
                .map(|i| LayerRecord {
                    name: format!("Custom{i}"),
                    kind: "copper".into(),
                    thickness: 0.035,
                    ..Default::default()
                })
                .collect();
            for layer in p.copper_layers() {
                let key = p.layer_key(layer);
                assert_eq!(
                    p.resolve_copper_layer(&key)?,
                    layer,
                    "{key} on a {count}-layer board names layer {}",
                    layer.index()
                );
            }
            assert_eq!(p.layer_key(Layer::Front), "F.Cu");
            assert_eq!(p.layer_key(p.bottom_layer()), "B.Cu");
        }
        assert_eq!(p.layer_key(Layer::from_index(1)?), "In1.Cu");
        Ok(())
    }
    #[test]
    fn four_layer_stackup_accepts_inner_track_index() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        p.board.layer_records = vec![
            LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: Some("signal".into()),
                ..Default::default()
            },
            LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                copper_role: Some("plane".into()),
                ..Default::default()
            },
            LayerRecord {
                name: "In2.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                copper_role: None,
                ..Default::default()
            },
            LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: Some("signal".into()),
                ..Default::default()
            },
        ];
        assert_eq!(p.copper_layer_count(), 4);
        p.board.tracks.push(Track {
            id: 100,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
            width: 0.2,
            layer: Layer::from_index(1)?,
            arc: None,
            preserved: PreservedSource::default(),
        });
        p.validate()?;
        Ok(())
    }
    #[test]
    fn track_on_inner_layer_refused_on_two_layer_board() -> Result<(), String> {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        p.board.tracks.push(Track {
            id: 100,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(1.0, 0.0),
            width: 0.2,
            layer: Layer::Back,
            arc: None,
            preserved: PreservedSource::default(),
        });
        p.validate()?;
        p.board.tracks[0].layer = Layer::from_index(2)?;
        assert!(p.validate().is_err());
        Ok(())
    }
    #[test]
    fn chamfer_outline_cuts_each_selected_corner_and_merges_meeting_cuts() {
        let all = chamfered_rect(
            Point::new(2.0, 2.0),
            pcbcraft_library::PadChamfer {
                ratio: 0.5,
                corners: pcbcraft_library::ChamferCorners::ALL,
            },
        );
        assert_eq!(all.len(), 4, "a fully cut square is a diamond");
        assert!((pcbcraft_geom::polygon_area(&all).abs() - 2.0).abs() < 1e-12);
        let one = chamfered_rect(
            Point::new(2.0, 1.0),
            pcbcraft_library::PadChamfer {
                ratio: 0.2,
                corners: pcbcraft_library::ChamferCorners {
                    top_left: true,
                    ..Default::default()
                },
            },
        );
        assert_eq!(one.len(), 5);
        assert!((pcbcraft_geom::polygon_area(&one).abs() - (2.0 - 0.02)).abs() < 1e-12);
        assert!(pcbcraft_geom::polygon_is_simple(&one));
    }

    fn thru_pin(number: &str, x: f64) -> pcbcraft_library::FootprintPad {
        pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: "thru_hole".into(),
            shape: "circle".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(0.8, 0.8),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    fn unplated_peg(x: f64, y: f64) -> pcbcraft_library::FootprintPad {
        pcbcraft_library::FootprintPad {
            number: String::new(),
            pad_type: "unplated".into(),
            shape: "circle".into(),
            position: Point::new(x, y),
            rotation: 0.0,
            size: Point::default(),
            layers: vec![],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(3.0, 3.0),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        }
    }

    #[test]
    fn validate_footprint_support_accepts_unplated_pegs_without_numbers() -> Result<(), String> {
        let definition = pcbcraft_library::FootprintDefinition {
            name: "PegConn".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![
                thru_pin("1", -2.54),
                thru_pin("2", 2.54),
                unplated_peg(-5.0, 5.0),
                unplated_peg(5.0, 5.0),
            ],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        validate_footprint_support(&definition)?;
        Ok(())
    }

    #[test]
    fn repeated_pad_numbers_are_accepted_by_validate_footprint_support() -> Result<(), String> {
        let definition = pcbcraft_library::FootprintDefinition {
            name: "SplitGnd".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![
                thru_pin("1", -2.54),
                thru_pin("1", 2.54),
                thru_pin("2", 5.08),
            ],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        validate_footprint_support(&definition)?;
        Ok(())
    }

    #[test]
    fn project_validate_rejects_root_sheet_name_that_matches_another_page() -> Result<(), String> {
        let mut p = Project {
            root_sheet_name: Some("Main".into()),
            ..Default::default()
        };
        p.sheets.push(Sheet {
            id: 1,
            name: "Main".into(),
            parent: None,
            entry: None,
            interchange_uuid: None,
        });
        assert!(
            p.validate()
                .is_err_and(|e| e.contains("duplicate sheet name"))
        );
        Ok(())
    }

    #[test]
    fn project_validate_rejects_unplated_footprint_pad_with_net() -> Result<(), String> {
        let peg = unplated_peg(0.0, 5.0);
        let definition = pcbcraft_library::FootprintDefinition {
            name: "PegOnly".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![thru_pin("1", 0.0), thru_pin("2", 2.54), peg.clone()],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: vec![],
        };
        validate_footprint_support(&definition)?;
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        let mut c = component_template("resistor", 2, "R1".into(), Point::default())
            .ok_or("missing template")?;
        c.pins[0].net = Some(1);
        c.pins[1].net = Some(1);
        c.library_footprint = Some(LibraryFootprint {
            library: "test".into(),
            definition: definition.clone(),
        });
        p.components.push(c);
        p.board.footprints.push(Footprint {
            id: 3,
            component: 2,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![
                Pad {
                    number: "1".into(),
                    offset: Point::new(0.0, 0.0),
                    diameter: 1.6,
                    net: Some(1),
                    castellated: None,
                    geometry: Some(definition.pads[0].clone()),
                },
                Pad {
                    number: "2".into(),
                    offset: Point::new(2.54, 0.0),
                    diameter: 1.6,
                    net: Some(1),
                    castellated: None,
                    geometry: Some(definition.pads[1].clone()),
                },
                Pad {
                    number: String::new(),
                    offset: peg.position,
                    diameter: 0.0,
                    net: Some(1),
                    castellated: None,
                    geometry: Some(peg),
                },
            ],
            preserved: PreservedSource::default(),
        });
        assert!(
            p.validate()
                .is_err_and(|e| e.contains("unplated footprint pad cannot carry a net"))
        );
        Ok(())
    }
}

#[cfg(test)]
mod art_tests {
    use super::*;

    #[test]
    fn art_shape_paths_match_the_canvas_rotation_sign() -> Result<(), String> {
        let shape = ArtShape::Rect {
            x: 10.0,
            y: 10.0,
            width: 20.0,
            height: 10.0,
            rotate: 90.0,
        };
        let paths = shape.paths();
        assert_eq!(paths.len(), 1, "a rectangle is one closed path");
        let path = paths.first().ok_or("no path")?;
        assert!(path.closed, "a rectangle closes");
        assert_eq!(path.points.len(), 4, "four corners");
        // Corners turn by +90 degrees about the centre (20, 15), the same
        // turn the canvas applies: (10,10) -> (25,5), (30,10) -> (25,25),
        // (30,20) -> (15,25), (10,20) -> (15,5).
        for (got, want) in path.points.iter().zip([
            Point::new(25.0, 5.0),
            Point::new(25.0, 25.0),
            Point::new(15.0, 25.0),
            Point::new(15.0, 5.0),
        ]) {
            assert!(
                (got.x - want.x).abs() < 1e-9 && (got.y - want.y).abs() < 1e-9,
                "corner {got:?} should be {want:?}"
            );
        }
        let circle = ArtShape::Circle {
            center: Point::new(5.0, 5.0),
            radius: 2.0,
        };
        assert_eq!(circle.circle(), Some((Point::new(5.0, 5.0), 2.0)));
        let ring = circle.paths();
        assert_eq!(ring.len(), 1);
        assert!(
            ring.first()
                .is_some_and(|p| p.closed && p.points.len() == 64),
            "a circle samples into a closed ring"
        );
        assert!(
            ArtShape::Text {
                at: Point::new(1.0, 1.0),
                text: "A".into(),
                size: 1.0,
                rotate: 0.0,
            }
            .paths()
            .is_empty(),
            "text needs a stroke font, so it draws no straight path"
        );
        Ok(())
    }

    #[test]
    fn art_shape_pick_distance_finds_strokes_and_labels() -> Result<(), String> {
        let line = ArtShape::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
        };
        assert!(
            (line.pick_distance(Point::new(5.0, 0.5)) - 0.5).abs() < 1e-9,
            "a line reads by segment distance"
        );
        let circle = ArtShape::Circle {
            center: Point::new(0.0, 0.0),
            radius: 5.0,
        };
        assert!(
            (circle.pick_distance(Point::new(5.0, 0.0)) - 0.0).abs() < 1e-9,
            "a circle reads on its radius"
        );
        let label = ArtShape::Text {
            at: Point::new(1.0, 2.0),
            text: "A".into(),
            size: 2.0,
            rotate: 0.0,
        };
        assert_eq!(
            label.pick_distance(Point::new(1.5, 2.5)),
            0.0,
            "text reads inside its cap-height box"
        );
        assert!(
            !art_vertices_distinct(&[Point::new(0.0, 0.0), Point::new(0.0, 0.0)]),
            "duplicate corners are caught before a poly is stored"
        );
        assert!(
            Point::new(1.0, 1.0).distance(Point::new(1.0, 1.0)) < ART_STROKE_MIN_MM,
            "a repeated click produces a stroke shorter than the minimum"
        );
        Ok(())
    }

    #[test]
    fn art_path_dots_follow_the_physical_pitch() -> Result<(), String> {
        let line = ArtShape::Line {
            start: Point::new(0.0, 0.0),
            end: Point::new(0.0, 10.0),
        };
        let path = line.paths().pop().ok_or("a line draws one path")?;
        let dots = path.dots(1.0);
        assert_eq!(
            dots.len(),
            11,
            "a mark every millimetre, both ends included"
        );
        assert!((dots[0].y - 0.0).abs() < 1e-9);
        assert!((dots[10].y - 10.0).abs() < 1e-9);
        assert_eq!(path.dots(0.0).len(), 0, "a pitch must be positive");
        Ok(())
    }

    #[test]
    fn mounting_hardware_fields_default_and_round_trip() -> Result<(), String> {
        let hole = Hole::round(11, Point::new(5.0, 5.0), 3.2);
        let mut with_hardware = hole.clone();
        with_hardware.screw_head_diameter = Some(8.0);
        with_hardware.washer_diameter = Some(12.0);
        with_hardware.standoff_diameter = Some(15.0);
        let json = serde_json::to_value(&with_hardware).map_err(|e| e.to_string())?;
        let back: Hole = serde_json::from_value(json).map_err(|e| e.to_string())?;
        assert_eq!(back, with_hardware);
        let plain: Hole = serde_json::from_value(serde_json::json!({
            "id": 12,
            "position": {"x": 1.0, "y": 2.0},
            "diameter": 2.5
        }))
        .map_err(|e| e.to_string())?;
        assert!(plain.screw_head_diameter.is_none());
        Ok(())
    }

    #[test]
    fn old_projects_with_round_holes_still_load() -> Result<(), String> {
        let hole: Hole = serde_json::from_value(
            serde_json::json!({"id":7,"position":{"x":3.0,"y":4.0},"diameter":3.2}),
        )
        .map_err(|e| e.to_string())?;
        assert!(!hole.is_slot(), "a plain drill has no second centre");
        assert_eq!(hole.finish(), hole.position);
        assert!((hole.length() - 3.2).abs() < 1e-12);
        let written = serde_json::to_value(&hole).map_err(|e| e.to_string())?;
        assert!(
            written.get("end").is_none(),
            "a round hole writes no second centre, so files stay as they were"
        );
        Ok(())
    }

    #[test]
    fn a_slot_reports_its_midpoint_and_overall_length() -> Result<(), String> {
        let hole = Hole {
            id: 8,
            position: Point::new(10.0, 5.0),
            diameter: 1.0,
            end: Some(Point::new(14.0, 5.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        };
        assert!(hole.is_slot());
        assert_eq!(hole.center(), Point::new(12.0, 5.0));
        assert!((hole.length() - 5.0).abs() < 1e-12);
        Ok(())
    }

    #[test]
    fn validation_refuses_a_collapsed_slot_and_one_off_the_board() -> Result<(), String> {
        let mut p = Project::default();
        p.board.holes.push(Hole {
            id: 9,
            position: Point::new(0.2, 5.0),
            diameter: 1.0,
            end: Some(Point::new(5.0, 5.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        assert!(
            p.validate()
                .is_err_and(|e| e.contains("slot must fit inside the board")),
            "a slot whose cap hangs over the rim is refused"
        );
        p.board.holes[0].position = Point::new(10.0, 5.0);
        p.board.holes[0].end = Some(Point::new(10.0, 5.0));
        assert!(
            p.validate().is_err(),
            "a slot with no distance between its centres is a round drill, not a slot"
        );
        p.board.holes[0].end = Some(Point::new(70.0, 5.0));
        assert!(p.validate().is_err(), "a slot spans at most 50 mm");
        Ok(())
    }

    #[test]
    fn legacy_project_json_loads_with_empty_parts_vector() -> Result<(), String> {
        let lib: ProjectLibrary = serde_json::from_value(serde_json::json!({
            "notices": [],
            "symbols": [],
            "footprints": []
        }))
        .map_err(|e| e.to_string())?;
        assert!(lib.parts.is_empty());
        Ok(())
    }

    #[test]
    fn old_layer_json_without_kind_field_parses_as_other() -> Result<(), String> {
        let layer: ArtLayer = serde_json::from_value(serde_json::json!({
            "id": 3,
            "name": "silkscreen top",
            "side": "top",
            "visible": true,
            "locked": false,
            "shapes": []
        }))
        .map_err(|e| e.to_string())?;
        assert!(matches!(layer.kind, ArtKind::Other));
        let saved = serde_json::to_value(&layer).map_err(|e| e.to_string())?;
        assert_eq!(
            saved["kind"], "other",
            "the default kind is written on save"
        );
        Ok(())
    }

    #[test]
    fn engrave_and_fabrication_layer_kinds_round_trip() -> Result<(), String> {
        let engrave: ArtLayer = serde_json::from_value(serde_json::json!({
            "id": 4,
            "name": "logo engrave",
            "side": "top",
            "kind": "engrave",
            "shapes": []
        }))
        .map_err(|e| e.to_string())?;
        assert!(matches!(engrave.kind, ArtKind::Engrave));
        let fab: ArtLayer = serde_json::from_value(serde_json::json!({
            "id": 5,
            "name": "board outline",
            "side": "top",
            "kind": "fabrication",
            "shapes": []
        }))
        .map_err(|e| e.to_string())?;
        assert!(matches!(fab.kind, ArtKind::Fabrication));
        let engrave_saved = serde_json::to_value(&engrave).map_err(|e| e.to_string())?;
        assert_eq!(engrave_saved["kind"], "engrave");
        let fab_saved = serde_json::to_value(&fab).map_err(|e| e.to_string())?;
        assert_eq!(fab_saved["kind"], "fabrication");
        Ok(())
    }
}

#[cfg(test)]
mod via_covering_tests {
    use super::*;

    #[test]
    fn component_inclusion_flags_default_and_omit_true_on_save() -> Result<(), String> {
        let json = r#"{"id":1,"reference":"R1","value":"10k","kind":"resistor","position":{"x":0.0,"y":0.0},"rotation":0.0,"pins":[]}"#;
        let c: Component = serde_json::from_str(json).map_err(|e| e.to_string())?;
        assert!(c.in_bom());
        assert!(c.in_placement());
        let saved = serde_json::to_string(&c).map_err(|e| e.to_string())?;
        assert!(
            !saved.contains("in_bom") && !saved.contains("in_placement"),
            "included parts omit the flags"
        );
        let mut excluded = c.clone();
        excluded.include_in_bom = false;
        excluded.include_in_placement = false;
        let saved = serde_json::to_string(&excluded).map_err(|e| e.to_string())?;
        assert!(saved.contains("\"in_bom\":false") && saved.contains("\"in_placement\":false"));
        Ok(())
    }

    fn with_via(drill: f64, covering: Option<ViaCovering>) -> Project {
        let mut p = Project::default();
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        p.board.vias.push(Via {
            id: 2,
            net: 1,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill,
            preserved: PreservedSource::default(),
            from_layer: None,
            to_layer: None,
            covering,
            covering_bottom: None,
            backdrill: None,
        });
        p
    }

    #[test]
    fn covering_round_trips_and_old_files_default_to_open() -> Result<(), String> {
        let mut p = with_via(0.3, Some(ViaCovering::TentedCovered));
        p.board.via_covering_default = ViaCovering::Plugged;
        let text = serde_json::to_string(&p).map_err(|e| e.to_string())?;
        assert!(text.contains("\"tented_covered\"") && text.contains("\"plugged\""));
        let back: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert_eq!(back.board.via_covering_default, ViaCovering::Plugged);
        assert_eq!(
            back.board.vias[0].covering,
            Some(ViaCovering::TentedCovered)
        );
        let plain = serde_json::to_string(&with_via(0.3, None)).map_err(|e| e.to_string())?;
        assert!(!plain.contains("covering"), "open boards write no covering");
        let old: Project = serde_json::from_str(&plain).map_err(|e| e.to_string())?;
        assert_eq!(old.board.via_covering_default, ViaCovering::Open);
        Ok(())
    }

    #[test]
    fn unknown_covering_is_refused_on_load_and_drillless_cover_is_invalid() -> Result<(), String> {
        let text = serde_json::to_string(&with_via(0.3, Some(ViaCovering::Tented)))
            .map_err(|e| e.to_string())?;
        let bad = text.replace("\"tented\"", "\"glued\"");
        assert!(serde_json::from_str::<Project>(&bad).is_err());
        assert!(
            with_via(0.0, Some(ViaCovering::Plugged))
                .validate()
                .is_err()
        );
        with_via(0.0, Some(ViaCovering::Open)).validate()?;
        with_via(0.3, Some(ViaCovering::FilledCapped)).validate()?;
        Ok(())
    }
}
