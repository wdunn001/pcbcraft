//! Crate root: symbol and footprint types read from library interchange files.
//! Submodule parsers and online sources live beside this file; types here are shared.
//!
//! # Rules
//! - Coordinates are millimetres in screen (y-down) space unless a field says otherwise.
//! - Parsed structs keep `raw_source` and `unsupported` for faithful export.
//!
//! # Dependencies
//! - crates/library/src/reader.rs
//! - crates/library/src/sexpr.rs
//! - crates/library/src/sources.rs
pub mod binary_library;
pub mod cad;
pub mod cad_cache;
pub mod celestial;
pub mod circuit;
pub mod component_kind;
pub mod compound;
pub mod connector_config;
pub mod connector_partnumber;
pub mod datasheet_extract;
pub use connector_partnumber::{
    BuildOptions, Constraint, FieldError, FieldKind, FieldSpec, FieldValue, ParsedPart, PartNumber,
    SeriesLimits, SeriesSpec, first_slice_specs, load_embedded_series,
};
pub mod cc0_component;
pub mod common;
mod connector_parametric;
mod connector_series_data;
mod connector_series_generate;
pub mod credentials;
pub mod digikey;
pub mod distributor_place;
pub mod element14;
mod footprint_check;
mod footprint_drawing_source;
mod footprint_generate;
mod footprint_pad_outline;
pub mod http_client;
pub mod ipc7351;
pub mod jlcpcb;
pub mod lcsc;
pub mod lcsc_drawings;
pub mod listing;
pub mod listing_adapters;
pub mod listing_compare;
pub mod model_transform;
pub mod mouser;
pub mod omitted_part;
pub mod online_import;
pub mod online_update;
pub mod open_library;
pub mod open_pool;
pub mod package_key;
pub mod package_text;
mod pad_kind;
pub mod param_body;
pub mod part_archive;
pub mod part_draft;
pub mod part_import;
pub mod part_match;
pub mod part_model;
mod part_record_validation;
pub mod part_search;
pub mod part_services;
pub mod part_sidecar;
pub mod part_types;
pub mod part_validation;
pub mod part_verify;
mod paths;
pub mod pcblib;
pub mod pin_kind;
pub mod pin_pad_map;
pub mod rate_limit;
mod reader;
pub mod schlib;
pub mod server_sources;
mod sexpr;
pub mod shared_parts;
pub mod snapmagic;
pub mod source_errors;
pub mod source_hosts;
pub mod source_log;
mod source_sign;
/// Online and fixture part sources (`PartSource` and distributor adapters).
pub mod sources;
pub mod static_registry;
mod symbol_check;
pub mod symbol_inherit;
pub mod symbol_sourcing;
mod validation;
pub mod wall_clock;
pub mod zip_read;
pub use component_kind::infer_component_kind;
pub use drop_in_check::{DropInFinding, DropInPart, DropInPin, DropInReport, drop_in_check};
pub use omitted_part::OmittedPartRecord;
pub mod builtin_part;
pub mod connector_catalog;
pub mod datasheet;
pub mod datasheet_annotations;
pub mod drop_in_check;
pub mod listing_search;
pub mod mcu;
pub mod mcu_record;
pub mod model_align;
pub mod open_import;
pub mod part_compare;
pub mod part_fields;
pub mod part_params;
pub mod part_substitutes;
pub mod web_http;
pub mod web_transport;
pub mod wrl;
pub use part_substitutes::{
    AlternatePart, MAX_SUBSTITUTE_TEXT, MAX_SUBSTITUTES_EACH, PART_SIDECAR_SUFFIX, PartSubstitutes,
    SecondSource, read_sidecar, sidecar_path_for_symbol, write_sidecar,
};
pub mod records;
pub mod samtec;
pub mod service_api;
pub mod service_client;
pub mod starter_models;
pub mod vendor_fields;
pub use builtin_part::{
    BuiltinPartListing, CitedHole, CitedPad, GeneratedBuiltinPart, LandBasis, LandPattern,
    LandStyle, PackagePin, PackageVariant, PartFile, builtin_ids, builtin_part_pin_pad_valid,
    catalog_listings, generate_builtin_catalog_part, generate_builtin_from_listing,
    generate_builtin_part, library_listings, listing_for, load_builtin, parse_part_file,
    validate_part_file,
};
pub use connector_parametric::{
    ConnectorParametricSpec, PARAMETRIC_MODEL_PATH, body_fits_courtyard, housing_length_mm,
};
pub use connector_series_data::{ConnectorSeriesSpec, series_spec};
pub use connector_series_generate::{
    ConnectorFieldError, ConnectorSeriesOptions, GeneratedConnectorPart, generate_connector_part,
    pin1_position,
};
pub use datasheet::{
    DEFAULT_CACHE_CAP_BYTES, DatasheetCache, DatasheetError, DatasheetTransport, FetchAnswer,
    MAX_PDF_BYTES, MAX_REDIRECTS, MAX_URL_BYTES, ProjectDatasheetRef, accept_datasheet_url,
    content_sha256, is_pdf,
};
pub use footprint_check::{
    FindingSeverity, FootprintFinding, MIN_COURTYARD_EXCESS_MM, check_footprint,
    courtyard_half_extents, courtyard_layer_is_back, is_courtyard_layer,
};
pub use footprint_drawing_source::{
    FootprintDrawingSource, FootprintDrawingView, check_footprint_drawing_view,
};
pub use footprint_generate::{LandPatternDensity, LandPatternParams, generate_footprint};
pub use ipc7351::generate_footprint_from_key;
pub use model_align::{
    SNAP_RADIUS_MM, SnapTarget, SnapTargetKind, footprint_snap_targets, pad_centres, pad_centroid,
    snap_point,
};
pub use model_transform::{
    model_mirror_y, model_pin1_cycle, model_rotate_z_90, normalize_degrees,
    refresh_model_raw_source,
};
pub use package_key::{PITCH_TOLERANCE_MM, PackageFamily, PackageKey, SPAN_TOLERANCE_MM};
pub use pad_kind::{MIN_NOTCH_MM, NotchPlace, PadKind, notched_rectangle};
pub use param_body::ParamBody;
pub use part_compare::{
    FootprintPadCompare, MAX_PART_COMPARE_OTHERS, PartCompareEntry, PartFieldRow, PartPinCompare,
    compare_one_part, compare_symbol_fields, effective_footprint_name,
};
pub use part_fields::{
    DESCRIPTION, MANUFACTURER, MPN, PARTS_TABLE_SUGGESTED_KEYS, STANDARD_SOURCING_KEYS,
    SUPPLIER_KEY_PREFIX, SUPPLIERS, is_standard_sourcing_key,
};
pub use part_import::{
    PartJson, load_symbol_footprint_files, part_from_library_bundle, read_part_json,
};
pub use part_sidecar::{
    PART_SIDECAR_EXTENSION, PART_SIDECAR_FORMAT, PART_SIDECAR_VERSION, PartAlternate,
    PartProvenance, PartSidecar, PartSidecarField, read_part_sidecar, sidecar_path_in_folder,
    write_part_sidecar,
};
pub use part_types::{
    DatasheetRef, FootprintSource, MAX_PARTS, Model3dRef, MpnSource, Orderable, Part, PartFamily,
    PinSpec, Requirement, TriangleMesh, Verification, VerificationChecks,
};
pub use part_validation::{
    PartCatalogFields, PartValidationFinding, PartValidationResult, ReplacementCheckResult,
    replacement_check, validate_catalog_fields, validate_part,
};
pub use part_verify::{VerifyContext, verify_part};
use pcbcraft_geom::Point;
pub use pin_kind::{PinKind, pin_electrical_type_for_kind, pin_kind_from_library_string};
pub use pin_pad_map::{
    PadRole, PinPadFinding, PinPadMap, PinPadRow, auto_fill, footprint_pad_labels, pad_label,
    validate_pin_pad_map,
};
pub use reader::{read_footprint, read_session_routes, read_specctra_session, read_symbols};
use serde::{Deserialize, Serialize};
pub use sexpr::{Error, Limits, Node, line_number_at_offset, parse, parse_limits};
pub use sexpr::{parse as parse_sexpr, parse_limits as parse_sexpr_limits};
pub use symbol_check::check_symbol;
pub use validation::{custom_polygon_error, keepout_outline_error};
pub use wrl::{read_wrl_file, read_wrl_mesh};

/// A schematic symbol definition parsed from the interchange format.
///
/// # Rules
/// - `name` must be unique within its library.
/// - Pin numbers must be unique within a unit.
/// - Pin positions are in y-down millimetres.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses this from .kicad_sym files.
/// - `crates/library/src/symbol_check.rs` validates this struct.
///
/// # Do not
/// - Add render-specific fields; this crate is a bounded reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolDefinition {
    /// Symbol name; must be unique within the library file.
    pub name: String,
    /// Default reference prefix, for example `U` or `R`.
    pub reference: String,
    /// Default value property from the symbol.
    pub value: String,
    /// Description property from the symbol.
    pub description: String,
    /// Keyword string used when searching the library.
    pub keywords: String,
    /// Default footprint filter string from the symbol.
    pub footprint: String,
    /// Name of the collection this part belongs to, for example "Common
    /// parts". Empty means the part has no set and is listed on its own.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub set: String,
    /// Pins across all units and alternate bodies.
    pub pins: Vec<SymbolPin>,
    /// Body graphics, each tied to a unit and alternate body index.
    pub graphics: Vec<UnitGraphic>,
    /// Parent symbol name when this definition extends another symbol.
    pub extends: Option<String>,
    /// Original interchange text kept for round-trip export.
    pub raw_source: String,
    /// Source constructs the reader recorded but does not model.
    pub unsupported: Vec<String>,
    /// Unknown S-expression snippets from the source file, re-emitted on export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<String>,
}
/// A single pin of a schematic symbol.
///
/// # Rules
/// - `position` is the connection point in y-down millimetres.
/// - `angle` is in KiCad convention (counterclockwise, y-up).
/// - `graphical_style` must be one of `PIN_GRAPHICAL_STYLES` or "line".
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses pins from .kicad_sym files.
/// - `crates/library/src/symbol_check.rs` validates pin placement.
///
/// # Do not
/// - Use `position` for rendering; convert to screen coordinates first.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymbolPin {
    /// Pin number as written in the library file.
    pub number: String,
    /// Pin name from the library file.
    pub name: String,
    /// Connection point in y-down millimetres.
    pub position: Point,
    /// KiCad angle, counterclockwise in a y-up Cartesian frame.
    pub angle: f64,
    /// Stem length from `position` toward the symbol body.
    pub length: f64,
    /// Electrical type token from the interchange format.
    pub electrical_type: String,
    /// Symbol unit index this pin belongs to.
    pub unit: u32,
    /// Alternate body index within the unit.
    pub body_style: u32,
    /// File token after the electrical type: line, inverted, clock, and the
    /// other standard shape keywords. Not the unit alternate-body index.
    #[serde(default = "default_pin_graphical_style")]
    pub graphical_style: String,
    /// When false the pin may stay in the library but is omitted from schematic views.
    #[serde(default = "default_pin_visible")]
    pub visible: bool,
}
fn default_pin_graphical_style() -> String {
    "line".into()
}
fn default_pin_visible() -> bool {
    true
}
/// Standard symbol pin shape tokens from the interchange format.
pub const PIN_GRAPHICAL_STYLES: &[&str] = &[
    "line",
    "inverted",
    "clock",
    "inverted_clock",
    "input_low",
    "clock_low",
    "output_low",
    "edge_clock_high",
    "non_logic",
];
impl SymbolPin {
    /// True when `style` is a known pin graphical decoration token.
    pub fn graphical_style_supported(style: &str) -> bool {
        PIN_GRAPHICAL_STYLES.contains(&style)
    }
    /// Inner end of the pin stem in y-down millimetres (connection is `position`).
    pub fn stem_end(&self) -> Point {
        let angle = self.angle.to_radians();
        self.position.offset(Point::new(
            self.length * angle.cos(),
            -self.length * angle.sin(),
        ))
    }
    fn inward(&self) -> Point {
        let angle = self.angle.to_radians();
        Point::new(angle.cos(), -angle.sin())
    }
    fn perpendicular(&self) -> Point {
        let angle = self.angle.to_radians();
        Point::new(angle.sin(), angle.cos())
    }
    fn mul(v: Point, scale: f64) -> Point {
        Point::new(v.x * scale, v.y * scale)
    }
    const DECO_RADIUS: f64 = 0.635;
    /// 16 points approximating a circle at `center` with `radius`.
    ///
    /// # Rules
    /// - Points are in y-down millimetres.
    /// - Returns 16 points regardless of radius.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `Point` from `pcbcraft_geom`.
    ///
    /// # Do not
    /// - Use for rendering; this is a geometry utility.
    pub fn circle_points(center: Point, radius: f64) -> Vec<Point> {
        (0..16)
            .map(|i| {
                let t = f64::from(i) * std::f64::consts::TAU / 16.0;
                center.offset(Point::new(radius * t.cos(), radius * t.sin()))
            })
            .collect()
    }
    fn bubble(&self) -> (Point, f64) {
        let inward = self.inward();
        (
            self.position.offset(Self::mul(inward, Self::DECO_RADIUS)),
            Self::DECO_RADIUS,
        )
    }
    fn clock_wedge(&self, depth: f64) -> Vec<Point> {
        let inward = self.inward();
        let perp = self.perpendicular();
        let half = Self::DECO_RADIUS;
        let base_a = self.position.offset(Self::mul(perp, -half));
        let base_b = self.position.offset(Self::mul(perp, half));
        let tip = self.position.offset(Self::mul(inward, depth));
        vec![base_a, base_b, tip]
    }
    fn active_low_tick(&self) -> Vec<Point> {
        let perp = self.perpendicular();
        let half = Self::DECO_RADIUS * 0.9;
        let at = self
            .position
            .offset(Self::mul(self.inward(), Self::DECO_RADIUS * 1.6));
        vec![
            at.offset(Self::mul(perp, -half)),
            at.offset(Self::mul(perp, half)),
        ]
    }
    fn non_logic_diamond(&self) -> Vec<Point> {
        let inward = self.inward();
        let perp = self.perpendicular();
        let r = Self::DECO_RADIUS * 0.75;
        vec![
            self.position.offset(Self::mul(inward, r)),
            self.position.offset(Self::mul(perp, r)),
            self.position.offset(Self::mul(inward, -r)),
            self.position.offset(Self::mul(perp, -r)),
        ]
    }
    /// Filled outline circles for bubble-style decorations at the connection.
    ///
    /// # Rules
    /// - Returns empty if the pin is not visible.
    /// - Returns empty for non-inverted and non-clock pins.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `decoration_bubbles_draw()` for the implementation.
    ///
    /// # Do not
    /// - Use for rendering; this is a geometry query.
    pub fn decoration_bubbles(&self) -> Vec<(Point, f64)> {
        self.decoration_bubbles_draw(true)
    }
    /// Bubbles at the connection for inverted and clock pins.
    ///
    /// # Rules
    /// - Returns empty if `require_visible` is true and the pin is not visible.
    /// - Returns empty for non-inverted and non-clock pins.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `decoration_bubbles()` for the visible-only variant.
    ///
    /// # Do not
    /// - Use for rendering; this is a geometry query.
    pub fn decoration_bubbles_draw(&self, require_visible: bool) -> Vec<(Point, f64)> {
        if require_visible && !self.visible {
            return Vec::new();
        }
        let bubble = |pin: &SymbolPin| pin.bubble();
        match self.graphical_style.as_str() {
            "inverted" | "output_low" => vec![bubble(self)],
            "inverted_clock" | "clock_low" => vec![bubble(self)],
            "input_low" => vec![bubble(self)],
            _ => Vec::new(),
        }
    }
    /// Closed or open polylines for non-circle pin decorations in y-down mm.
    ///
    /// # Rules
    /// - Returns empty if the pin is not visible.
    /// - Returns empty for plain "line" pins.
    /// - Paths are in y-down millimetres.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `decoration_paths_draw()` for the implementation.
    ///
    /// # Do not
    /// - Use for rendering; this is a geometry query.
    pub fn decoration_paths(&self) -> Vec<Vec<Point>> {
        self.decoration_paths_draw(true)
    }
    /// Non-circle decoration paths for clock and active-low pins.
    ///
    /// # Rules
    /// - Returns empty if `require_visible` is true and the pin is not visible.
    /// - Returns empty for plain "line" pins.
    /// - Paths are in y-down millimetres.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `decoration_paths()` for the visible-only variant.
    ///
    /// # Do not
    /// - Use for rendering; this is a geometry query.
    pub fn decoration_paths_draw(&self, require_visible: bool) -> Vec<Vec<Point>> {
        if (require_visible && !self.visible) || self.graphical_style == "line" {
            return Vec::new();
        }
        let mut paths = Vec::new();
        let push_wedge = |paths: &mut Vec<Vec<Point>>, pin: &SymbolPin, depth: f64| {
            paths.push(pin.clock_wedge(depth));
        };
        match self.graphical_style.as_str() {
            "inverted" | "output_low" => {}
            "clock" => push_wedge(&mut paths, self, Self::DECO_RADIUS * 1.4),
            "inverted_clock" => {
                push_wedge(&mut paths, self, Self::DECO_RADIUS * 1.4);
            }
            "input_low" => {
                push_wedge(&mut paths, self, Self::DECO_RADIUS * 1.2);
                paths.push(self.active_low_tick());
            }
            "clock_low" => {
                push_wedge(&mut paths, self, Self::DECO_RADIUS * 1.2);
            }
            "edge_clock_high" => push_wedge(&mut paths, self, Self::DECO_RADIUS * 0.85),
            "non_logic" => paths.push(self.non_logic_diamond()),
            _ => {}
        }
        paths
    }
}
/// A graphic primitive associated with a symbol unit.
///
/// # Rules
/// - `unit` indexes the symbol unit this graphic belongs to.
/// - `body_style` indexes the alternate body within that unit.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses unit graphics.
/// - `crates/library/src/symbol_check.rs` validates unit indexing.
///
/// # Do not
/// - Treat `body_style` as a pin body style; those are separate.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitGraphic {
    /// Symbol unit index for this graphic.
    pub unit: u32,
    /// Alternate body index within the unit.
    pub body_style: u32,
    /// Bounded primitive drawn for this unit and body.
    pub primitive: Graphic,
}
/// A bounded graphic primitive from a symbol or footprint.
///
/// # Rules
/// - All coordinates are in y-down millimetres.
/// - `layer` is the KiCad layer name as a string.
/// - `fill` is one of "none", "default", "solid", "hatched".
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses graphics.
/// - `crates/library/src/symbol_check.rs` validates graphic bounds.
///
/// # Do not
/// - Add render-specific primitives; this crate is a bounded reader.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Graphic {
    /// Straight stroke between two points.
    Line {
        /// Start point in y-down millimetres.
        start: Point,
        /// End point in y-down millimetres.
        end: Point,
        /// Stroke width in millimetres.
        width: f64,
        /// Layer name from the interchange file.
        layer: String,
    },
    /// Axis-aligned rectangle outline or fill.
    Rectangle {
        /// One corner in y-down millimetres.
        start: Point,
        /// Opposite corner in y-down millimetres.
        end: Point,
        /// Outline width in millimetres.
        width: f64,
        /// Fill mode token from the interchange file.
        fill: String,
        /// Layer name from the interchange file.
        layer: String,
    },
    /// Circle or ring on a layer.
    Circle {
        /// Centre in y-down millimetres.
        center: Point,
        /// Radius in millimetres.
        radius: f64,
        /// Outline width in millimetres.
        width: f64,
        /// Fill mode token from the interchange file.
        fill: String,
        /// Layer name from the interchange file.
        layer: String,
    },
    /// Circular arc through three points.
    Arc {
        /// Arc start in y-down millimetres.
        start: Point,
        /// Point on the arc between start and end.
        mid: Point,
        /// Arc end in y-down millimetres.
        end: Point,
        /// Stroke width in millimetres.
        width: f64,
        /// Layer name from the interchange file.
        layer: String,
    },
    /// Open or closed polyline.
    Polyline {
        /// Vertices in order, y-down millimetres.
        points: Vec<Point>,
        /// Stroke width in millimetres.
        width: f64,
        /// Fill mode token from the interchange file.
        fill: String,
        /// Layer name from the interchange file.
        layer: String,
    },
    /// Text label on a layer.
    Text {
        /// Anchor position in y-down millimetres.
        position: Point,
        /// Rotation in degrees from the interchange file.
        angle: f64,
        /// Literal text content.
        text: String,
        /// Text size as (width, height) in millimetres.
        size: Point,
        /// Layer name from the interchange file.
        layer: String,
    },
}
/// One net of a Specctra design session and the component pins it names,
/// each pin given as a (reference, pin number) pair.
///
/// # Rules
/// - `name` is the net name from the session file.
/// - `pins` lists (reference, pin_number) pairs for each pin on the net.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses session nets.
///
/// # Do not
/// - Assume pin order is meaningful; nets are unordered.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionNet {
    /// Net name from the routing session file.
    pub name: String,
    /// Pins on the net as (reference designator, pin number) pairs.
    pub pins: Vec<(String, String)>,
}

/// Routed copper read from a design session file before it is applied to a board.
///
/// # Rules
/// - Coordinates and widths are millimetres in the board plane (y down).
/// - Wires carry at least two points; vias carry a padstack name and one position.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses session routes.
///
/// # Do not
/// - Treat this as a complete session file; only routes are read.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRoutes {
    /// Straight or multi-segment wires in file order.
    pub wires: Vec<SessionRouteWire>,
    /// Placed vias in file order.
    pub vias: Vec<SessionRouteVia>,
}

/// One wire from the session `network_out` section.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRouteWire {
    /// Net name from the enclosing `net` block or the wire.
    pub net: String,
    /// Copper layer name from the path.
    pub layer: String,
    /// Stroke width in millimetres.
    pub width_mm: f64,
    /// Vertices along the path in millimetres.
    pub points: Vec<Point>,
}

/// One via from the session `network_out` section.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionRouteVia {
    /// Padstack or via type name from the session file.
    pub name: String,
    /// Net name from the enclosing `net` block or the via.
    pub net: String,
    /// Centre position in millimetres.
    pub position: Point,
}
/// A footprint definition parsed from the interchange format.
///
/// # Rules
/// - `name` must be unique within its library.
/// - Pad numbers must be unique.
/// - All coordinates are in y-down millimetres.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses this from .kicad_mod files.
/// - `crates/library/src/footprint_check.rs` validates this struct.
///
/// # Do not
/// - Add render-specific fields; this crate is a bounded reader.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintDefinition {
    /// Footprint name; unique within the library file.
    pub name: String,
    /// Description from footprint properties.
    pub description: String,
    /// Keyword string used when searching the library.
    pub keywords: String,
    /// Copper pads on the footprint.
    pub pads: Vec<FootprintPad>,
    /// Outline and documentation graphics on the footprint.
    pub graphics: Vec<Graphic>,
    /// A 3D model reference when the footprint carries one. The transform is
    /// kept exactly as the source states it; this tool records and re-emits
    /// it without rendering geometry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Model3D>,
    /// Design rule overrides scoped to this footprint: a local copper
    /// clearance and solder mask/paste margin shifts in millimetres. The
    /// clearance tightens checks; the margins are recorded and exported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rules: Option<FootprintRules>,
    /// Explicit 3D box body size in footprint-local millimetres, centred on the
    /// footprint origin. When set, the 3D view and mechanical exports use this
    /// width, depth and height instead of pad-derived defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub box_body: Option<FootprintBoxBody>,
    /// Datasheet page and drawing view the pads were taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<FootprintDrawingSource>,
    /// Original interchange text kept for round-trip export.
    pub raw_source: String,
    /// Source constructs the reader recorded but does not model.
    pub unsupported: Vec<String>,
    /// Unknown S-expression snippets from the source file, re-emitted on export.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub retained: Vec<String>,
}
/// Width, depth and height of a simple box body for 3D preview and export.
///
/// # Rules
/// - All sizes are in millimetres and must be between 0.05 and 100.
/// - The outline is centred on the footprint origin in the board plane.
///
/// # Dependencies
/// - crates/engine/src/authoring.rs stores this on a project-library footprint.
/// - crates/io/src/part_bodies.rs reads it when building meshes beside STEP bodies
///
/// # Do not
/// - Use this for 2D courtyard or fab outlines; those stay in footprint graphics.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintBoxBody {
    pub width: f64,
    pub depth: f64,
    pub height: f64,
}
impl FootprintBoxBody {
    /// Counter-clockwise rectangle centred on the footprint origin.
    pub fn outline(&self) -> Vec<Point> {
        let hx = self.width / 2.0;
        let hy = self.depth / 2.0;
        vec![
            Point::new(-hx, -hy),
            Point::new(hx, -hy),
            Point::new(hx, hy),
            Point::new(-hx, hy),
        ]
    }
}
/// Per-footprint design rule overrides. Each value is a millimetre amount;
/// a negative margin shrinks the paste or mask opening.
///
/// # Rules
/// - `clearance` overrides the global copper clearance for this footprint.
/// - `mask_margin` and `paste_margin` shift the solder mask and paste openings.
/// - All values are optional; absent fields use the global defaults.
/// - `keepouts` are the areas the footprint carries, such as under an antenna.
/// - `zones` are copper zones carried inside the footprint.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses footprint rules.
/// - `crates/library/src/footprint_check.rs` applies these overrides.
///
/// # Do not
/// - Use negative clearance values; that would invert the check.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintRules {
    /// Local copper clearance override in millimetres when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// Solder mask opening margin in millimetres; negative shrinks the opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin: Option<f64>,
    /// Solder paste opening margin in millimetres; negative shrinks the opening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste_margin: Option<f64>,
    /// Areas that keep copper or parts out around the placed footprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<FootprintKeepout>,
    /// Copper zones carried inside the footprint.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<FootprintCopperZone>,
}
/// Most keepout areas one footprint carries.
pub const MAX_FOOTPRINT_KEEPOUTS: usize = 64;
/// Most copper zones one footprint carries.
pub const MAX_FOOTPRINT_ZONES: usize = 64;
/// Most vertices of one keepout outline.
pub const MAX_KEEPOUT_VERTICES: usize = 1024;
/// An area a footprint keeps clear, such as the space around an antenna.
///
/// # Rules
/// - `outline` is an open simple polygon in footprint-local, y-down millimetres.
/// - `arcs`, when non-empty, holds one optional arc midpoint per edge of `outline`.
/// - `layers` are source layer names, `*.Cu` and `F&B.Cu` included, as authored on the top.
/// - A true flag forbids that kind of object inside the outline.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses it.
/// - `crates/doc/src/keepout.rs` places it on the board.
///
/// # Do not
/// - Store board coordinates here; the area moves with its part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintKeepout {
    /// Name from the source; empty when it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Layer names the area applies to.
    pub layers: Vec<String>,
    /// Corners of the area.
    pub outline: Vec<Point>,
    /// Optional arc midpoints, one per edge from `outline[i]` to the next corner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<Option<Point>>,
    /// Tracks may not enter.
    pub tracks: bool,
    /// Vias may not enter.
    pub vias: bool,
    /// Pads of other parts may not enter.
    pub pads: bool,
    /// Poured copper may not enter.
    pub copper_pour: bool,
    /// Other parts may not enter. Recorded and exported.
    pub footprints: bool,
}
fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
/// A copper zone carried inside a footprint definition.
///
/// # Rules
/// - `outline` is an open simple polygon in footprint-local, y-down millimetres.
/// - `arcs`, when non-empty, holds one optional arc midpoint per edge of `outline`.
/// - `layers` are source layer names, `*.Cu` and `F&B.Cu` included, as authored on the top.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses it.
/// - `crates/doc/src/keepout.rs` moves it between footprint and board coordinates.
///
/// # Do not
/// - Store board coordinates here; the zone moves with its part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintCopperZone {
    /// Name from the source; empty when it has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Net ordinal from the source; 0 when unassigned.
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub net: u32,
    /// Net name from the source; empty when unassigned.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub net_name: String,
    /// Layer names the zone applies to.
    pub layers: Vec<String>,
    /// Corners of the zone outline.
    pub outline: Vec<Point>,
    /// Optional arc midpoints, one per edge from `outline[i]` to the next corner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<Option<Point>>,
    /// Whether the zone is filled.
    #[serde(default)]
    pub filled: bool,
    /// Minimum copper thickness in millimetres, when stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_thickness: Option<f64>,
    /// Pad connection clearance in millimetres, when stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// Thermal relief gap in millimetres, when stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_gap: Option<f64>,
    /// Thermal bridge width in millimetres, when stated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal_bridge_width: Option<f64>,
    /// Pad connection mode (`"yes"`, `"no"`, or `"thru_hole_only"`), empty when default.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub connect_pads: String,
}
/// A reference to a 3D model file attached to a footprint, with the
/// placement transform from the source file's coordinate frame.
///
/// # Rules
/// - `path` is the file path as recorded in the source.
/// - `scale` defaults to [1, 1, 1] if not specified.
/// - Transform fields are in the source file's coordinate frame.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses model references.
///
/// # Do not
/// - Assume the model file exists; this is a reference only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Model3D {
    /// Model file path as written in the source footprint.
    pub path: String,
    /// Translation from the footprint origin in millimetres.
    #[serde(default)]
    pub offset: [f64; 3],
    /// Per-axis scale factor; defaults to 1 when omitted in the source.
    #[serde(default = "unit_scale")]
    pub scale: [f64; 3],
    /// Rotation about X, Y and Z in degrees.
    #[serde(default)]
    pub rotate: [f64; 3],
    /// Base64 compact model travelling with the project when the source file is absent.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub embedded: String,
    /// Component name inside a companion CAD project, when the file holds more than one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cad_part: Option<String>,
    /// Stable body id for re-import alignment across CAD edits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body_id: Option<String>,
    /// Exact model S-expression copied from the source file.
    pub raw_source: String,
}
fn unit_scale() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}
/// A single pad of a footprint.
///
/// # Rules
/// - `position` is the pad centre in y-down millimetres.
/// - `size` is (x, y) in millimetres; both must be positive.
/// - `shape` must be one of the supported pad shapes.
/// - `polygon` is only populated for `custom` pads.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses pads from .kicad_mod files.
/// - `crates/library/src/footprint_pad_outline.rs` computes pad outlines.
///
/// # Do not
/// - Use `position` for rendering; convert to screen coordinates first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FootprintPad {
    /// Pad number as written in the library file.
    pub number: String,
    /// Pad type token from the source (for example smd or thru_hole).
    pub pad_type: String,
    /// Shape name string before `shape_kind` classification.
    pub shape: String,
    /// Pad centre in y-down millimetres relative to the footprint origin.
    pub position: Point,
    /// Pad rotation in degrees.
    pub rotation: f64,
    /// Pad size (x, y) in millimetres.
    pub size: Point,
    /// Copper and mask layer names from the source.
    pub layers: Vec<String>,
    /// Through-hole drill specification; `None` for surface-mount pads.
    pub drill: Option<Drill>,
    /// Corner radius ratio for `roundrect` pads.
    pub roundrect_ratio: Option<f64>,
    /// Corner cuts of a `chamfered` pad; absent for every other shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chamfer: Option<PadChamfer>,
    /// Pad-local copper outline of a `custom` pad as an open vertex ring.
    /// The rectangular anchor given by `size` must lie inside it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub polygon: Vec<Point>,
    /// Exact pad S-expression copied from the source file.
    pub raw_source: String,
}
/// Most vertices accepted in a custom pad polygon.
///
/// # Rules
/// - Used by `footprint_pad_outline.rs` to bound custom pad outlines.
/// - Values above this are rejected during footprint parsing.
///
/// # Dependencies
/// - `crates/library/src/footprint_pad_outline.rs` enforces this limit.
///
/// # Do not
/// - Change this without updating the footprint parser's validation.
pub const MAX_PAD_POLYGON_VERTICES: usize = 256;
/// Corners removed from a chamfered pad, named in pad-local y-down coordinates.
///
/// # Rules
/// - Each field is a boolean indicating whether that corner is chamfered.
/// - `ALL` constant represents all four corners chamfered.
/// - `any()` returns true if at least one corner is chamfered.
///
/// # Dependencies
/// - `crates/library/src/footprint_pad_outline.rs` uses this to compute outlines.
///
/// # Do not
/// - Change the field names; they map to the source file's corner flags.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChamferCorners {
    /// Chamfer the top-left corner in pad-local y-down coordinates.
    pub top_left: bool,
    /// Chamfer the top-right corner in pad-local y-down coordinates.
    pub top_right: bool,
    /// Chamfer the bottom-left corner in pad-local y-down coordinates.
    pub bottom_left: bool,
    /// Chamfer the bottom-right corner in pad-local y-down coordinates.
    pub bottom_right: bool,
}
impl ChamferCorners {
    /// All four corners selected for chamfering.
    pub const ALL: Self = Self {
        top_left: true,
        top_right: true,
        bottom_left: true,
        bottom_right: true,
    };
    /// True if at least one corner is selected.
    pub fn any(self) -> bool {
        self.top_left || self.top_right || self.bottom_left || self.bottom_right
    }
}
/// A chamfer cuts each selected corner by `ratio` times the shorter pad side
/// along both edges. The ratio is in (0, 0.5].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PadChamfer {
    /// Chamfer depth as a fraction of the shorter pad side, in (0, 0.5].
    pub ratio: f64,
    /// Which pad corners are chamfered.
    pub corners: ChamferCorners,
}
/// Classified copper shape for a footprint pad.
///
/// # Rules
/// - Values come from `FootprintPad::shape_kind`, not from hand-parsing `shape`.
/// - `Unsupported` means the stored shape string did not match a known pattern.
///
/// # Dependencies
/// - crates/library/src/lib.rs `FootprintPad::shape_kind`
/// - crates/library/src/footprint_pad_outline.rs uses the classified shape for outlines.
///
/// # Do not
/// - Re-emit the source from this enum alone; use the pad's `shape` string on export.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PadShape<'a> {
    /// Circular pad.
    Circle,
    /// Rectangular pad.
    Rect,
    /// Oval pad with independent x and y size.
    Oval,
    /// Rectangular pad with rounded corners; `ratio` is the `roundrect_rratio` value.
    RoundRect { ratio: f64 },
    /// Rectangular pad with chamfered corners.
    Chamfered(PadChamfer),
    /// Pad outline from a custom polygon vertex list.
    Custom { polygon: &'a [Point] },
    /// Shape string or geometry the reader could not classify.
    Unsupported,
}
impl FootprintPad {
    /// Typed view of this pad's copper shape.
    ///
    /// # Rules
    /// - Returns `PadShape::Unsupported` for unknown shape strings.
    /// - Returns `PadShape::Custom` only if `polygon` is non-empty.
    ///
    /// # Dependencies
    /// - crates/library/src/lib.rs `PadShape` enum for the return type.
    ///
    /// # Do not
    /// - Use for rendering; this is a classification query.
    pub fn shape_kind(&self) -> PadShape<'_> {
        match (self.shape.as_str(), self.chamfer) {
            ("circle", _) => PadShape::Circle,
            ("rect", _) => PadShape::Rect,
            ("oval", _) => PadShape::Oval,
            ("roundrect", _) => PadShape::RoundRect {
                ratio: self.roundrect_ratio.unwrap_or(0.0),
            },
            ("chamfered", Some(chamfer)) => PadShape::Chamfered(chamfer),
            ("custom", _) if !self.polygon.is_empty() => PadShape::Custom {
                polygon: &self.polygon,
            },
            _ => PadShape::Unsupported,
        }
    }
}
/// Drill specification for a pad hole.
///
/// # Rules
/// - `size` is (x, y) in millimetres; circular holes have equal values.
/// - `offset` is relative to the pad centre in y-down millimetres.
///
/// # Dependencies
/// - `crates/library/src/reader.rs` parses drill specs.
/// - `crates/library/src/footprint_check.rs` validates drill sizes.
///
/// # Do not
/// - Treat `size` as radius; it is diameter.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drill {
    /// Hole size (x, y) as diameters in millimetres; equal values mean a round hole.
    pub size: Point,
    /// Drill centre offset from the pad centre in y-down millimetres.
    pub offset: Point,
}

#[cfg(test)]
mod pin_graphical_tests {
    use super::*;
    #[test]
    fn inverted_clock_decoration_includes_connection_bubble() {
        let pin = SymbolPin {
            number: "1".into(),
            name: "CLK".into(),
            position: Point::new(0.0, 0.0),
            angle: 0.0,
            length: 2.54,
            electrical_type: "input".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "inverted_clock".into(),
            visible: true,
        };
        let bubbles = pin.decoration_bubbles();
        assert_eq!(bubbles.len(), 1);
        let (center, radius) = bubbles[0];
        assert!(
            (pin.position.distance(center) - radius).abs() < 0.05,
            "connection sits on the bubble outline"
        );
        assert!(!pin.decoration_paths().is_empty());
    }
}
pub mod bipolar_generator;
pub mod bjt_pinout;
pub mod bridge_generator;
pub mod bridge_pinout;
/// Generic pin header and socket strip generators.
pub mod header_generator;
pub mod inductor_generator;
pub mod led_tvs_generator;
pub mod passive_generator;
pub mod passive_series;
pub mod polarized_capacitor_generator;
pub mod resistor_network_generator;
pub mod resistor_network_pinout;
pub mod test_point_generator;
pub mod timing_generator;
#[cfg(feature = "vendor-integrations")]
pub mod vendor_integrations;
pub use bipolar_generator::{
    BipolarRatings, GeneratedBipolar, bipolar_value_text, generate_bipolar,
};
pub use bjt_pinout::{
    BipolarPackage, BipolarPolarity, BjtPinout, BjtTerminal, apply_terminal_names,
    bjt_pinout_by_id, bjt_pinouts_for_package, symbol_matches_pinout, validate_bjt_geometry,
};
pub use bridge_generator::{BridgeRatings, GeneratedBridge, bridge_value_text, generate_bridge};
pub use bridge_pinout::{
    BridgePackage, BridgePinout, BridgeTerminal,
    apply_terminal_names as apply_bridge_terminal_names, bridge_pinout_by_id, bridge_pinouts,
    validate_bridge_geometry,
};
pub use header_generator::{
    GeneratedHeader, HeaderConnectorKind, HeaderGeneratorInput, HeaderPinout, PITCHES_MM,
    POSITIONS_PER_ROW_MAX, POSITIONS_PER_ROW_MIN, generate_header, header_input_uses_custom_map,
    header_physical_pad_labels, pin_pad_preview_rows, swap_pin_pad_on_strip,
};
pub use inductor_generator::{
    GeneratedInductor, INDUCTOR_PINOUTS, InductorPinout, generate_inductor,
};
pub use led_tvs_generator::{
    GeneratedLedTvs, LED_PACKAGES, LedTvsKind, POLAR_PINOUTS, PolarPinout, SYMMETRIC_PINOUT,
    TVS_PACKAGES, TvsTopology, generate_led, generate_tvs, offered_pinouts, pinout_by_id,
    pins_match_pads,
};
pub use passive_generator::{GeneratedPassive, generate_passive};
pub use polarized_capacitor_generator::{
    ELECTROLYTIC_PITCHES, GeneratedPolarCap, POLAR_CAP_PINOUTS, PolarCapKind, PolarCapPinout,
    TANTALUM_CASES, electrolytic_land_dims, generate_electrolytic, generate_tantalum,
};
pub use resistor_network_generator::{
    GeneratedResistorNetwork, NetworkPinoutChoice, NetworkRatings, generate_bussed_network,
    generate_isolated_network, network_value_text,
};
pub use resistor_network_pinout::{
    BussedPinout, BussedTerminal, IsolatedPinout, IsolatedTerminal, NetworkPackage, NetworkStyle,
    apply_bussed_names, apply_isolated_names, bussed_pinout_by_id, bussed_pinouts,
    isolated_pinout_by_id, isolated_pinouts, validate_bussed_geometry, validate_isolated_geometry,
};
pub use test_point_generator::{
    GeneratedTestPoint, TestPointPinout, TestPointStyle, generate_test_point, pin_pad_map_for,
};
pub use timing_generator::{
    CRYSTAL_PINOUTS, CrystalPinout, GeneratedTimingPart, OSCILLATOR_PINOUTS, OscillatorPinout,
    TIMING_FREQUENCY_MAX_HZ, TIMING_FREQUENCY_MIN_HZ, TimingKind, TimingPackage,
    frequencies_for_decade, generate_timing_part, pad_role_lines,
};
