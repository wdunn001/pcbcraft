//! Native project persistence and original, limited KiCad PCB / preview writers.
// Native-only paths (keychain, disk caches, background model loads) are compiled out of the
// browser build, which leaves their shared helpers unused there.
#![cfg_attr(
    target_arch = "wasm32",
    allow(dead_code, unused_imports, unused_variables)
)]
use crate::board_edge::write_dxf_edge;
use pcbcraft_doc::{Project, ProjectLibrary, Variant};
use pcbcraft_geom::Point;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
#[cfg(not(target_arch = "wasm32"))]
use std::io::Write;
use std::path::{Component, Path};
mod assembly_drawing;
pub mod assembly_profiles;
mod backdrill;
mod bitmap_trace;
mod board_edge;
mod board_import;
mod board_mesh;
mod bom_flavour;
mod bom_sheet;
mod bring_up;
mod companion_cad;
#[cfg(not(target_arch = "wasm32"))]
mod datasheet;
mod drawing_frame;
mod drill_table;
mod enclosure;
pub mod export_package;
mod firmware_target;
pub mod formats;
mod gerber_fidelity;
mod gerber_pour;
pub mod gerber_preset;
mod mesh_material;
mod migrate;
mod model_preview;
mod model_vendor_zip;
mod orientation;
mod parametric_body;
mod placement_flavour;
#[cfg(not(target_arch = "wasm32"))]
mod replace;
#[cfg(not(target_arch = "wasm32"))]
pub use replace::replace_with_backup;
#[cfg(feature = "plugin-firmware-target")]
pub mod plugins;
mod silk_font;
mod solidcraft;
mod solidcraft_enclosure;
mod solidcraft_format;
mod solidcraft_model;
mod starter_models;
mod stencil;
mod stencil_laser;
pub use board_mesh::bench_project_600_parts;
mod large_board_bench;
pub use large_board_bench::bench_project_10k_pads;
mod capture_import;
mod compliance_list;
mod datasheet_cache;
mod diff;
mod distributor_credentials;
mod drawn;
mod export_validate;
mod fab_drawing;
mod fab_export;
mod fab_layers;
mod fiber_laser;
mod generate;
mod gerber;
mod gerber_arc;
mod gerber_job;
mod gerber_origin;
mod idf;
mod import_cache;
mod interface_profile;
mod ipc2581_export;
mod layers;
mod library_render;
mod machine_library;
mod machine_profile;
mod model_align;
mod model_cache;
mod model_compact;
mod model_load;
mod model_resolve;
mod neoden_yy1;
mod package;
mod panel_export;
mod param_body_step;
pub mod part_bodies;
mod part_model;
mod plot_read;
mod raster;
mod registry;
mod schematic_import;
mod schematic_sim;
mod scope_export;
mod si_export;
mod spice_netlist;
mod step_merge;
mod step_read;
pub use part_bodies::part_boxes;
mod spice_raw;
mod uv_print;
mod vrml_read;
mod wave_csv;
pub use bitmap_trace::{
    MAX_IMAGE_SIDE, MAX_TRACE_CONTOURS, MAX_TRACE_VERTICES, TraceOptions, bitmap_trace_polygons,
    decode_embedded_png, decode_png, embedded_bytes, read_png_base64,
};
/// Bitmap trace constants, options, and functions for converting images to polygon traces.
/// # Dependencies
/// - crates/io/src/bitmap_trace.rs
pub use schematic_import::{
    import_summary, read_schematic_interchange, read_schematic_interchange_path,
    read_schematic_interchange_text,
};
mod cam;
mod cam_drill;
mod cam_shapes;
mod compliance_report;
mod gcode_stats;
mod snapmaker;
pub use assembly_drawing::{assembly_drawing_pdfs, drawing_svg as assembly_drawing_svg};
/// Assembly house profiles for centroid files and Gerber component layers.
/// # Dependencies
/// - crates/io/src/assembly_profiles.rs
pub use assembly_profiles::{
    AssemblyPlacementProfile, BottomRotationPolicy, PlacementField, PlacementRow, export_rotation,
    gerber_component_layers, placement_rows, placement_text_with_profile,
};
pub use board_edge::{DxfOutlineSource, dxf_import_outline};
pub use board_import::{
    ImportCounts, ImportReport, read_board_interchange, read_board_interchange_report,
    read_board_interchange_with_rules,
};
pub use board_mesh::{
    BoardMesh, COPPER_THICKNESS, MASK_THICKNESS, MAX_TRIANGLES, MeshLayers, MeshPart, ModelLookup,
    ModelPlacement, ModelStatus, PartKind, SILK_THICKNESS, apply_matrix,
    board_carved_outline_rings, board_mesh, board_mesh_with_dir, board_outer_ring, model_matrix,
    with_models,
};
pub use bom_flavour::{
    BomColumn, BomLimits, BomProfile, BomTable, DERIVED_TOKENS, ExportOptions, MissingField,
    PART_FIELDS, PartField, bom_profile, bom_profiles, default_bom_profile, default_export_values,
    limit_notes, parse_bom_flavours, profile_of, render_bom, table_from_items,
};
pub use bom_sheet::{BomSheetParams, BomSheetRow, bom_sheet_generic_csv, bom_sheet_rows};
pub use bring_up::{bring_up_export_files, bring_up_plan_csv, bring_up_plan_markdown};
pub use cam::{
    CncProfile, Dialect, GcodeWriter, IsolationGcodeResult, IsolationOptions,
    MirrorAxis as CamMirrorAxis, RubRegion, Side, Spindle, Tool, isolation_gcode,
    isolation_options_from_value, isolation_paths, isolation_toolpaths, rubout_paths,
};
pub use cam_drill::{
    CamProfile, CutDirection, Dialect as DrillDialect, DrillHit, DrillOptions, DrillOrder,
    DrillTool, OutlineCompensation, OutlineOptions, Tabs, Tool as DrillMillTool, ToolChange,
    drill_gcode, drill_tools, outline_gcode,
};
pub use cam_shapes::{LayerShape, layer_shapes as cam_layer_shapes};
pub use capture_import::{CaptureChannel, ImportedCapture, import_capture};
pub use companion_cad::{
    COMPANION_FORMAT_STAMP, COMPANION_METADATA_KEY, COMPANION_SCHEMA, companion_cache_token,
    companion_integrity_hash, companion_step_sidecar_recheck_paths, content_sha256_hex,
    is_companion_interop_stub, is_companion_project_path, load_companion_stub_model,
    model_reference, parse_stub, read_companion_project_file, resolve_step_bytes,
    restamp_companion_integrity, write_board_sink, write_footprint_body,
};
pub use compliance_list::{
    EntityMatch, EntityMatchConfidence, ListUpdateSummary, builtin_compliance_list,
    builtin_compliance_list_ids, bundled_list_name_tokens, collect_snapshot_tokens,
    compliance_list_from_toml, compliance_list_to_toml, diff_compliance_lists, match_entity_name,
    normalize_compliance_name, snapshot_staleness_note,
};
pub use compliance_report::{
    ComplianceReportFormat, ComplianceReportOptions, RuleSetLine, SnapshotLine, WaiverLine,
    compliance_report_bytes, compliance_report_markdown,
};
#[cfg(not(target_arch = "wasm32"))]
pub use datasheet::HttpDatasheetTransport;
pub use datasheet_cache::{DatasheetCacheResult, fetch_datasheet_cache};
pub use diff::{DesignChange, DesignDiff, project_diff};
pub use distributor_credentials::{
    auth_headers_for_distributor, clear_distributor_credential, set_distributor_credential,
};
pub use drawing_frame::{
    DrawingFrameLayout, MappedDrawPage, content_plot_transform, draw_drawing_frame,
    drawing_frame_layout, drawing_frame_svg_fragment, render_framed_view, resolve_meta_template,
    uses_drawing_frame,
};
pub use drawn::{
    DrawnLayerPlots, conformal_coat_assembly_note, conformal_coat_keepout_gerber, drawn_layer_plots,
};
pub use drill_table::{DRILL_TABLE_HEADER, DrillRow, SpanKind, drill_table, drill_table_lines};
/// Functions for generating layer plots from drawn graphics.
/// # Dependencies
/// - crates/io/src/drawn.rs
pub use enclosure::{EnclosureScan, PlanarFace, ScanBounds, ScannedDatum, read_enclosure_step};
pub use export_package::{
    PackageOutput, availability, build_package, build_package_with_previous, bundled_packages,
    content_format, find_package, preview_package_files,
};
pub use export_validate::{
    stored_zip_entry, stored_zip_entry_names, validate_fabrication_package_file,
    validate_ipc2581_document, validate_odb_package,
};
pub use fab_drawing::{fab_drawing_pdf, fab_drawing_svg};
pub use fab_export::{DrillFunction, via_mask_opening, via_mask_opening_on_face};
/// The fiber laser package.
/// # Dependencies
/// - crates/io/src/fiber_laser.rs
pub use fiber_laser::{
    FIBER_CUT_NOTE, FIBER_LASER_STEPS, FiberLaserOptions, FiberLaserPackage, fiber_laser_package,
};
pub use firmware_target::{firmware_config_compare, firmware_target_files};
pub use gcode_stats::{GcodeStats, ToolpathSegment, gcode_stats, gcode_toolpath};
pub use generate::{
    GeneratedOutput, download_entries, generate, migrate_loaded_project, output_hash,
    write_generated,
};
use gerber::coordinate;
/// Gerber file generation for copper, solder mask, paste and silk layers.
/// # Dependencies
/// - crates/io/src/gerber.rs
pub use gerber::{gerber_copper, gerber_mask, gerber_paste, gerber_silk};
/// Gerber job file generation and zipping.
/// # Dependencies
/// - crates/io/src/gerber_job.rs
pub use gerber_arc::{
    DEFAULT_MAX_DEVIATION_MM, GerberArcOptions, GerberArcReport, validate_gerber_arc,
};
pub use gerber_job::{gerber_job, gerber_zip, with_fixed_clock};
/// Re-export of the RGBA image type from the image crate for use by callers.
pub use image::RgbaImage;
pub use import_cache::{ImportCache, default_import_cache_dir};
pub use interface_profile::{
    interface_profile_content_hash, interface_profile_from_toml, interface_profile_to_toml,
};
/// Layer shape types and functions for extracting shapes from project layers.
/// # Dependencies
/// - crates/io/src/layers.rs
pub use layers::{
    FabLayer, GerberCopperCounts, LayerShapes, Shape, ShapePolarity, copper_shape_counts,
    drill_centers, fab_layer_from_name, fabrication_point, gerber_copper_counts, layer_shapes,
    legend_shapes,
};
use library_render::*;
pub use machine_library::{
    CopyState, blank_machine, copy_state, duplicate_machine, has_placement_writer,
    library_machines, placement_job, resolve_machine_profile,
};
pub use machine_profile::{
    builtin_machine_profile, builtin_machine_profile_ids, builtin_machine_profiles,
    machine_profile_from_toml, machine_profile_to_toml,
};
pub use mesh_material::{
    MaterialClass, MaterialDraw, MaterialLights, MaterialSurface, classify_model_color,
    linear_to_srgb_byte, material_surface, parametric_body_material, shade_material_pixel,
    srgb_channel_to_linear, srgb_to_linear,
};
pub use migrate::{CURRENT_VERSION, migrate, read_project};
/// 3D board mesh types and functions for generating mesh representations of PCBs.
/// # Dependencies
/// - crates/io/src/board_mesh.rs
pub use model_align::{
    AutoAlignResult, COARSE_ALIGN_MM, auto_align_model, model_lead_points, shift_mesh,
    test_chip_mesh,
};
pub use model_cache::ModelCache;
pub use model_compact::{
    decode_compact, decode_compact_base64, encode_compact, encode_compact_base64, source_digest,
};
pub use model_load::{
    LOADER_VERSION, LoadedModel, MAX_MODEL_BYTES, MAX_MODEL_FACES, MAX_MODEL_VERTICES,
    ModelCacheKey, ModelError, SharedModel, companion_model_cache_key, load_model,
    load_model_with_part, model_cache_key, model_cache_key_solidcraft_path,
    model_extension_supported,
};
pub use model_preview::{MODEL_PREVIEW_SIZE, ModelPreviewOptions, preview_loaded_model};
pub use model_resolve::{resolve_library_path, resolve_model_path};
pub use model_vendor_zip::first_step_from_vendor_zip;
pub use neoden_yy1::{
    NeodenYy1Options, NeodenYy1Output, YyLayout, YySide, neoden_yy1_from_artifact_settings,
    placement_neoden_yy1,
};
/// Package file constants, types, and functions for creating package archives.
/// # Dependencies
/// - crates/io/src/package.rs
pub use package::{
    ExportFindingCounts, MANIFEST_NAME, MAX_PACKAGE_FILES, MAX_PREVIOUS_PACKAGE_BYTES,
    PACKAGE_CREATION_DATE, PackageEntry, attach_revision_notes_entry, package_manifest,
    package_revision_notes, package_stored_zip_entries, package_zip, previous_bom_from_package,
};
/// Panel fabrication file and placement text generation.
/// # Dependencies
/// - crates/io/src/panel_export.rs
pub use panel_export::{panel_fabrication_files, panel_placement_text};
pub use param_body_step::step_param_body;
#[cfg(not(target_arch = "wasm32"))]
pub use part_model::gltf_bounds;
pub use pcbcraft_doc::Layer;
pub use placement_flavour::{
    AngleRange, BottomRotation, ColumnField, DnpRule, PlacementColumn, PlacementFlavour,
    PlacementOptions, PlacementOrigin, PlacementOutput, PlacementUnits, RotationOffset,
    bundled_placement_flavours, flavour_rotation, placement_flavour_from_toml, placement_flavoured,
};
/// Plot file reading types and functions for parsing Gerber and Excellon files.
/// # Dependencies
/// - crates/io/src/plot_read.rs
pub use plot_read::{
    MAX_PLOT_ZIP_BYTES, PlotAperture, PlotDrillHit, PlotDrillTool, PlotFlash, PlotHint, PlotLayer,
    PlotLayerKind, PlotPackage, PlotStroke, count_flashes_and_draws, distance_mm, layer_bounds,
    load_plot_folder, load_plot_zip, parse_excellon_drill, parse_gerber_layer, parse_xnc_drill,
};
/// Rasterization types and functions for converting vector shapes to raster images.
/// # Dependencies
/// - crates/io/src/raster.rs
pub use raster::{
    Raster, RasterDepth, RasterOptions, RasterPixels, RegMarkShape, RegistrationMarks,
    layer_raster, raster_bmp, raster_job_pngs, raster_png, raster_svg, rasterize_shapes,
};
pub use registry::{build_catalogue, generate_index_html, rebuild_site, verify_registry_manifest};
pub use schematic_sim::{
    SchematicNetlist, build_schematic_netlist, build_schematic_netlist_for_dc, sim_pins,
    spice_netlist,
};
pub use scope_export::{ScopePngOptions, render_scope_png, write_scope_csv};
pub use si_export::{impedance_table_csv, si_net_results_csv, touchstone_text};
pub use snapmaker::{
    ResolvedMillTool, SnapmakerSettings, drill_mill_tool, drill_tool_ids_from_settings,
    mill_drill_cam_profile, mill_spindle_rpm, mill_tool_change_mode, resolve_mill_tool,
    snapmaker_cnc_profile, snapmaker_drill_cam_profile, snapmaker_files, snapmaker_finalize,
    snapmaker_settings, spindle_percent, spindle_percent_for_tool,
};
/// SolidCraft board export and interchange test helpers.
/// # Dependencies
/// - crates/io/src/solidcraft/mod.rs
pub use solidcraft::{
    Bounds, PartSnapshot, SOLIDCRAFT_FORMAT, SOLIDCRAFT_METADATA_KEY, SOLIDCRAFT_SCHEMA,
    SolidcraftLayers, bounds_close, design_as_value, designs_equal, part_snapshots,
    solidcraft_board, solidcraft_counts, transforms_close,
};
pub use solidcraft_enclosure::{
    DEFAULT_ENCLOSURE_OPACITY, EnclosureBody, append_enclosure_parts, attach_enclosure_file,
    enclosure_bytes, solidcraft_has_board_export_frame, solidcraft_scene,
    solidcraft_scene_with_placement,
};
/// SolidCraft design subset reader and writer (plain JSON and stored ZIP containers).
/// # Dependencies
/// - crates/io/src/solidcraft_format.rs
pub use solidcraft_format::{
    CONTAINER_VERSION, MAX_CONTAINER_ENTRIES, MAX_CONTAINER_EXPANDED, SUPPORTED_FORMAT,
    SolidcraftAppearances, SolidcraftComponent, SolidcraftDesign, SolidcraftOccurrence,
    read_solidcraft, read_solidcraft_container, read_solidcraft_json, write_solidcraft_container,
    write_solidcraft_json,
};
/// SPICE netlist writer, transient card, and plain exponent number formatting.
/// # Dependencies
/// - crates/io/src/spice_netlist.rs
pub use spice_netlist::{TranCard, spice_number, write_spice_netlist};
/// SPICE raw plot limits, parsed plot types, and `read_spice_raw`.
/// # Dependencies
/// - crates/io/src/spice_raw.rs
pub use spice_raw::{
    MAX_HEADER_LINES, MAX_POINTS, MAX_QUOTED_ERROR_LINE_BYTES, MAX_RAW_BYTES, MAX_VARIABLES,
    SpiceRawPlot, SpiceRawSample, SpiceRawVariable, read_spice_raw,
};
pub use starter_models::{cache_subdir, materialize, resolve_path};
pub use stencil::{
    AreaRatioWarning, STENCIL_CUT_FILE_NAME, StencilCutFile, StencilManifest, StencilOptions,
    area_ratio_warnings, paste_gerber_files, stencil_cut_files, stencil_cut_svg, stencil_files,
    stencil_manifest_text, stencil_options_from_settings, validate_stencil_kerf_mm,
    validate_stencil_options,
};
pub use stencil_laser::{LaserBoardCutOptions, laser_board_cut_dxf, laser_board_cut_svg};
pub use step_read::STEP_TOLERANCE_MM;
/// UV printing types, profiles, and job file generation functions.
/// # Dependencies
/// - crates/io/src/uv_print.rs
pub use uv_print::{
    UvPrintArtwork, UvPrintExperiment, UvPrintOptions, UvPrintSide, UvPrintWhiteLayer,
    eufymake_e1_profile, uv_print_artwork, write_uv_print_job_files,
};
pub use wave_csv::{read_wave_csv, write_wave_csv};

/// Maximum size in bytes for project files, 8 MiB.
pub const MAX_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// Load a project from a JSON file at the given path.
/// # Rules
/// - Validates the loaded project structure
///
/// # Do not
/// - Call with paths to non-JSON files
pub fn load(path: &Path) -> Result<Project, String> {
    let project = load_for_open(path)?;
    project.validate()?;
    Ok(project)
}

/// Read a project file and migrate it, without validating it.
/// # Rules
/// - The caller validates; `Session::open_project` folds nets that share a
///   name first and then validates, because `Project::validate` refuses a
///   repeated net name.
///
/// # Do not
/// - Hand the result to anything that assumes a valid project.
pub fn load_for_open(path: &Path) -> Result<Project, String> {
    load_text_for_open(&read_text(path)?)
}

/// Read a project from its text and migrate it, without validating it.
/// Why: the browser build has no disk, so a design that ships inside the
/// program opens from its text and never from a path.
/// # Rules
/// - The caller validates, exactly as for `load_for_open`.
///
/// # Dependencies
/// - crates/io/src/lib.rs (`migrate_loaded_project`)
///
/// # Do not
/// - Touch the file system here; this runs in the browser build.
pub fn load_text_for_open(text: &str) -> Result<Project, String> {
    // The document model reads copper layer names against the stackup itself
    // (legacy files without the naming marker keep their index-derived names).
    let source_version = migrate::file_version_in_json(text)?;
    let mut project = migrate::parse_project(text)?;
    migrate_loaded_project(&mut project, Some(source_version))?;
    Ok(project)
}
/// Read a text file at the given path, enforcing the 8 MiB size limit.
/// # Rules
/// - Reads raw bytes up to the limit plus one, rejects by byte length, then checks UTF-8.
///
/// # Do not
/// - Call with paths to binary files
pub fn read_text(path: &Path) -> Result<String, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("project exceeds 8 MiB".into());
    }
    std::str::from_utf8(&bytes)
        .map(|text| text.to_owned())
        .map_err(|e| e.to_string())
}
/// Read a binary file at the given path, enforcing the 8 MiB size limit.
pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("file exceeds 8 MiB".into());
    }
    Ok(bytes)
}
/// Write bytes to a file atomically using a temporary file and rename.
/// # Rules
/// - Uses sync_all before rename to ensure durability
/// - Creates temp file in the same directory as the target
#[cfg(not(target_arch = "wasm32"))]
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent).map_err(|e| e.to_string())?;
    temporary.write_all(bytes).map_err(|e| e.to_string())?;
    temporary.as_file().sync_all().map_err(|e| e.to_string())?;
    temporary.persist(path).map_err(|e| e.to_string())?;
    Ok(())
}
/// Write bytes to a file atomically. On wasm32, returns an error because
/// host filesystem writes are not available.
/// # Rules
/// - On wasm32, always returns an error with a helpful message
#[cfg(target_arch = "wasm32")]
pub fn atomic_write(_path: &Path, _bytes: &[u8]) -> Result<(), String> {
    Err("host filesystem writes are unavailable in the browser; download support is planned".into())
}
/// Save a project to a JSON file at the given path.
///
/// When `previous_path` names another file and the new path sits in a different folder, each
/// referenced companion model file and its STEP sidecars are copied beside the new design so
/// folder-relative companion model paths keep working.
/// # Rules
/// - Validates the project before saving
/// - Uses atomic write to prevent corruption
pub fn save_project(
    project: &Project,
    path: &Path,
    previous_path: Option<&Path>,
) -> Result<(), String> {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(previous) = previous_path {
        companion_cad::copy_companion_folder_for_relocated_save(project, previous, path)?;
    }
    atomic_write(path, &save_bytes(project)?)
}

/// Save a project without relocating companion CAD sidecars.
pub fn save(project: &Project, path: &Path) -> Result<(), String> {
    save_project(project, path, None)
}

/// Serialize a validated project to JSON bytes for upload and download round-trips.
pub fn save_bytes(project: &Project) -> Result<Vec<u8>, String> {
    save_bytes_with_cloud(project, false)
}

/// Serialize for cloud upload, keeping `collab_seq` only while inside a collaborative room.
pub fn save_bytes_for_cloud(
    project: &Project,
    in_collaborative_room: bool,
) -> Result<Vec<u8>, String> {
    save_bytes_with_cloud(project, in_collaborative_room)
}

fn save_bytes_with_cloud(
    project: &Project,
    in_collaborative_room: bool,
) -> Result<Vec<u8>, String> {
    project.validate()?;
    let mut export = project.clone();
    if !in_collaborative_room {
        export.collab_seq = None;
    }
    // The document model writes the stackup copper names and the naming marker.
    let root = serde_json::to_value(&export).map_err(|e| e.to_string())?;
    let bytes = serde_json::to_vec_pretty(&root).map_err(|e| e.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("project exceeds 8 MiB".into());
    }
    Ok(bytes)
}

/// What an uploaded or picked file contains after validation.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenKind {
    Project(Box<Project>),
    Library(Box<pcbcraft_doc::ProjectLibrary>),
    Footprint(Box<pcbcraft_library::FootprintDefinition>),
    Symbols(Vec<pcbcraft_library::SymbolDefinition>),
}

#[derive(Deserialize)]
struct LibraryCollectionFile {
    format: String,
    version: u32,
    library: pcbcraft_doc::ProjectLibrary,
}

/// Classify and parse design bytes from an upload or download round-trip.
pub fn open_document(bytes: &[u8], filename_hint: &str) -> Result<OpenKind, String> {
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("file exceeds 8 MiB".into());
    }
    let ext = Path::new(filename_hint)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    match ext {
        "kicad_mod" => {
            let text = std::str::from_utf8(bytes).map_err(|_| "footprint file must be UTF-8")?;
            let footprint = pcbcraft_library::read_footprint(text).map_err(|e| e.to_string())?;
            footprint.validate().map_err(|e| e.to_string())?;
            return Ok(OpenKind::Footprint(Box::new(footprint)));
        }
        "kicad_sym" => {
            let text = std::str::from_utf8(bytes).map_err(|_| "symbol file must be UTF-8")?;
            let symbols = pcbcraft_library::read_symbols(text).map_err(|e| e.to_string())?;
            for symbol in &symbols {
                symbol.validate().map_err(|e| e.to_string())?;
            }
            return Ok(OpenKind::Symbols(symbols));
        }
        "zip" => {
            let project = archive_project(bytes)?;
            return Ok(OpenKind::Project(Box::new(project)));
        }
        _ => {}
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        if let Ok(file) = serde_json::from_str::<LibraryCollectionFile>(text)
            && file.format == "pcbcraft-library"
            && file.version == 1
        {
            file.library.validate()?;
            return Ok(OpenKind::Library(Box::new(file.library)));
        }
        if let Ok(source_version) = migrate::file_version_in_json(text)
            && let Ok(mut project) = migrate::parse_project(text)
            && migrate_loaded_project(&mut project, Some(source_version)).is_ok()
            && project.validate().is_ok()
        {
            return Ok(OpenKind::Project(Box::new(project)));
        }
    }
    if bytes.starts_with(b"PK\x03\x04")
        && let Ok(project) = archive_project(bytes)
        && project.validate().is_ok()
    {
        return Ok(OpenKind::Project(Box::new(project)));
    }
    Err("unrecognized or invalid design file".into())
}

/// Build a ZIP archive from named entries (browser multi-file downloads).
pub fn zip_named(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    zip_entries(entries)
}
fn quote(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".into())
}

/// The pin name of one pad in a design file. Router files need a name per pad,
/// so a repeat of a number is written `39@1`, `39@2` and so on.
fn specctra_pin(footprint: &pcbcraft_doc::Footprint, index: usize) -> String {
    let number = footprint
        .pads
        .get(index)
        .map_or("", |pad| pad.number.as_str());
    match footprint.pad_ordinal(index) {
        0 => number.to_owned(),
        repeat => format!("{number}@{repeat}"),
    }
}

fn specctra_layer_id(p: &Project, layer: pcbcraft_doc::Layer) -> String {
    p.layer_name(layer)
}
/// Clockwise turn on screen for a drawing text graphic, matching the board and
/// sheet canvas (`paint_turned_text`).
fn project_graphic_text_turn(g: &pcbcraft_doc::Graphic) -> f64 {
    if g.rotation.abs() < 1e-9 {
        0.0
    } else if g.layer == "board" {
        -g.rotation
    } else {
        g.rotation
    }
}

/// SVG fragment for one project graphic: its outline as a stroked polyline, or a
/// text element for the text shape.
fn project_graphic_svg(g: &pcbcraft_doc::Graphic) -> String {
    if g.shape == "text" {
        let anchor = g.points.first().copied().unwrap_or_default();
        let spin = {
            let clockwise = project_graphic_text_turn(g);
            if clockwise.abs() < 1e-9 {
                String::new()
            } else {
                format!(
                    " transform=\"rotate({} {} {})\"",
                    clockwise, anchor.x, anchor.y
                )
            }
        };
        return format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"{}\" dominant-baseline=\"text-before-edge\"{}>{}</text>",
            anchor.x,
            anchor.y,
            g.width,
            spin,
            escape(&g.text)
        );
    }
    let points = g
        .outline()
        .unwrap_or_else(|| g.points.clone())
        .iter()
        .map(|p| format!("{},{}", p.x, p.y))
        .collect::<Vec<_>>()
        .join(" ");
    format!(
        "<polyline points=\"{points}\" fill=\"none\" stroke=\"#5ae0bc\" stroke-width=\"{}\"/>",
        g.width.min(0.4)
    )
}
/// Text drawn for a label, with per-kind punctuation.
fn label_text(l: &pcbcraft_doc::Label, net_name: &str) -> String {
    match l.kind.as_str() {
        "global" => format!("{{{net_name}}}"),
        "hierarchical" => format!("/{net_name}"),
        "bus" => l.text.clone(),
        _ => net_name.to_string(),
    }
}
fn uuid(id: u64, kind: usize) -> String {
    format!("{kind:08x}-0000-4000-8000-{id:012x}")
}
fn footprint_bounds(p: &Project, f: &pcbcraft_doc::Footprint) -> (Point, Point) {
    let points = f.drawing_points(p);
    let min = points
        .iter()
        .fold(Point::new(f64::INFINITY, f64::INFINITY), |bounds, p| {
            Point::new(bounds.x.min(p.x), bounds.y.min(p.y))
        });
    let max = points.iter().fold(
        Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        |bounds, p| Point::new(bounds.x.max(p.x), bounds.y.max(p.y)),
    );
    if min.valid() && max.valid() {
        (min, max)
    } else {
        (Point::new(-3.4, -1.4), Point::new(3.4, 1.4))
    }
}

/// CRC-32 (IEEE, reflected polynomial) over a byte slice, for ZIP entries and
/// the fabrication package manifest that repeats them.
pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc = (crc >> 8) ^ CRC_TABLE[((crc as u8) ^ byte) as usize];
    }
    !crc
}
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// A self-contained project archive: a ZIP file (stored, no compression)
/// holding design.json plus one entry per attached text file, written
/// without any compression dependency.
pub fn archive_zip(p: &Project) -> Result<Vec<u8>, String> {
    let design = serde_json::to_string_pretty(p).map_err(|e| e.to_string())?;
    let mut entries: Vec<(String, Vec<u8>)> = vec![("design.json".into(), design.into_bytes())];
    for file in &p.files {
        entries.push((
            format!("files/{}", file.name),
            file.data.clone().into_bytes(),
        ));
    }
    zip_entries(&entries)
}

/// Build a stored (uncompressed) ZIP file from named byte entries, in the
/// order given. Every entry carries the fixed 1980-01-01 stamp and no
/// attributes, so the same entries always produce the same bytes. Names are
/// limited to 255 bytes, entries to 65535 and the archive to 4 GiB, the plain
/// limits of the format this writer emits.
pub fn zip_entries(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    zip_entries_with(entries, true)
}

/// The same writer without the name checks, so a test can build the hostile
/// archives a reader must refuse.
#[cfg(test)]
pub(crate) fn zip_entries_unchecked(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    zip_entries_with(entries, false)
}

fn zip_entries_with(entries: &[(String, Vec<u8>)], check_names: bool) -> Result<Vec<u8>, String> {
    let count = u16::try_from(entries.len())
        .map_err(|_| "a stored ZIP holds at most 65535 entries".to_string())?;
    let mut zip: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset = 0u32;
    let mut seen = std::collections::BTreeSet::new();
    for (name, data) in entries {
        if name.is_empty() || name.len() > 255 {
            return Err("archive entry names are 1 to 255 bytes".into());
        }
        if check_names && name.contains("..") {
            return Err(format!("unsafe archive entry name {name}"));
        }
        if !seen.insert(name.clone()) && check_names {
            return Err(format!("duplicate archive entry name {name}"));
        }
        let size = u32::try_from(data.len())
            .map_err(|_| format!("{name} is larger than the 4 GiB a stored ZIP address"))?;
        let name_len = u16::try_from(name.len())
            .map_err(|_| format!("{name} has a name longer than 255 bytes"))?;
        let crc = crc32(data);
        let mut local = Vec::new();
        local.extend_from_slice(b"PK\x03\x04");
        local.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&size.to_le_bytes());
        local.extend_from_slice(&name_len.to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(data);
        let mut dir = Vec::new();
        dir.extend_from_slice(b"PK\x01\x02");
        dir.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        dir.extend_from_slice(&crc.to_le_bytes());
        dir.extend_from_slice(&size.to_le_bytes());
        dir.extend_from_slice(&size.to_le_bytes());
        dir.extend_from_slice(&name_len.to_le_bytes());
        dir.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        dir.extend_from_slice(&offset.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(&local);
        central.extend_from_slice(&dir);
        offset = offset
            .checked_add(
                u32::try_from(local.len())
                    .map_err(|_| format!("{name} makes the archive too large"))?,
            )
            .ok_or_else(|| "the archive is larger than the 4 GiB of a stored ZIP".to_string())?;
    }
    let directory_start = u32::try_from(zip.len())
        .map_err(|_| "the archive is larger than the 4 GiB of a stored ZIP".to_string())?;
    let central_size = u32::try_from(central.len())
        .map_err(|_| "the archive directory is larger than a stored ZIP allows".to_string())?;
    zip.extend_from_slice(&central);
    zip.extend_from_slice(b"PK\x05\x06");
    zip.extend_from_slice(&[0, 0, 0, 0]);
    zip.extend_from_slice(&count.to_le_bytes());
    zip.extend_from_slice(&count.to_le_bytes());
    zip.extend_from_slice(&central_size.to_le_bytes());
    zip.extend_from_slice(&directory_start.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    Ok(zip)
}

/// Read back the project stored in an archive written by `archive_zip`.
pub fn archive_project(bytes: &[u8]) -> Result<Project, String> {
    let eocd = bytes
        .windows(22)
        .rposition(|w| w.starts_with(b"PK\x05\x06"))
        .ok_or_else(|| "not a project archive: no archive directory".to_string())?;
    let read_u16 = |at: usize| -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) };
    let read_u32 = |at: usize| -> u32 {
        u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    };
    let entries = read_u16(eocd + 10) as usize;
    let mut at = read_u32(eocd + 16) as usize;
    let mut design: Option<&[u8]> = None;
    for _ in 0..entries {
        if !bytes[at..].starts_with(b"PK\x01\x02") || at + 46 > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let size = read_u32(at + 20) as usize;
        let name_len = read_u16(at + 28) as usize;
        let extra_len = read_u16(at + 30) as usize;
        let comment_len = read_u16(at + 32) as usize;
        let local_at = read_u32(at + 42) as usize;
        if name_len == 0 || at + 46 + name_len > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let name = &bytes[at + 46..at + 46 + name_len];
        if name == b"design.json" {
            if local_at + 30 > bytes.len() || !bytes[local_at..].starts_with(b"PK\x03\x04") {
                return Err("corrupt archive entry header".into());
            }
            let local_name = read_u16(local_at + 26) as usize;
            let local_extra = read_u16(local_at + 28) as usize;
            if local_at + 30 + local_name > bytes.len()
                || &bytes[local_at + 30..local_at + 30 + local_name] != name
            {
                return Err("archive entry headers disagree about the name".into());
            }
            let data_at = local_at + 30 + local_name + local_extra;
            if data_at + size > bytes.len() {
                return Err("archive entry runs past the end of the file".into());
            }
            design = Some(&bytes[data_at..data_at + size]);
        }
        at += 46 + name_len + extra_len + comment_len;
    }
    let design = design.ok_or_else(|| "archive holds no design.json".to_string())?;
    let text = std::str::from_utf8(design).map_err(|_| "design.json is not UTF-8".to_string())?;
    let source_version =
        migrate::file_version_in_json(text).map_err(|e| format!("design.json is invalid: {e}"))?;
    let mut project =
        migrate::parse_project(text).map_err(|e| format!("design.json is invalid: {e}"))?;
    // This also drops stale variant entries, which validation would refuse.
    migrate_loaded_project(&mut project, Some(source_version))
        .map_err(|e| format!("design.json is invalid: {e}"))?;
    project
        .validate()
        .map_err(|e| format!("archived design is invalid: {e}"))?;
    Ok(project)
}

/// Portable reusable block: one template schematic page and the library it needs.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct DesignBlock {
    pub format: String,
    pub version: u32,
    pub sheet: pcbcraft_doc::Sheet,
    pub components: Vec<pcbcraft_doc::Component>,
    pub nets: Vec<pcbcraft_doc::Net>,
    pub ports: Vec<pcbcraft_doc::Port>,
    pub wires: Vec<pcbcraft_doc::Wire>,
    pub drawn_wires: Vec<pcbcraft_doc::DrawnWire>,
    pub labels: Vec<pcbcraft_doc::Label>,
    pub library: pcbcraft_doc::ProjectLibrary,
}

fn sheet_object_ids(project: &Project, sheet: pcbcraft_doc::Id) -> BTreeSet<pcbcraft_doc::Id> {
    let mut nets = BTreeSet::new();
    for c in project.components.iter().filter(|c| c.sheet == sheet) {
        for pin in &c.pins {
            if let Some(net) = pin.net {
                nets.insert(net);
            }
        }
    }
    for p in project.ports.iter().filter(|p| p.sheet == sheet) {
        nets.insert(p.net);
    }
    nets
}

/// Write one template page and its dependencies into a stored ZIP archive.
pub fn design_block_zip(project: &Project, sheet: pcbcraft_doc::Id) -> Result<Vec<u8>, String> {
    let Some(sheet_row) = project.sheets.iter().find(|s| s.id == sheet).cloned() else {
        return Err("sheet does not exist".into());
    };
    if !project.components.iter().any(|c| c.sheet == sheet) {
        return Err("sheet has no components".into());
    }
    let net_ids = sheet_object_ids(project, sheet);
    let block = DesignBlock {
        format: "pcbcraft-block".into(),
        version: 1,
        sheet: sheet_row,
        components: project
            .components
            .iter()
            .filter(|c| c.sheet == sheet && c.instance.is_none())
            .cloned()
            .collect(),
        nets: project
            .nets
            .iter()
            .filter(|n| net_ids.contains(&n.id) && n.instance.is_none())
            .cloned()
            .collect(),
        ports: project
            .ports
            .iter()
            .filter(|p| p.sheet == sheet)
            .cloned()
            .collect(),
        wires: project
            .wires
            .iter()
            .filter(|w| {
                project
                    .component(w.from.component)
                    .is_some_and(|c| c.sheet == sheet)
                    && project
                        .component(w.to.component)
                        .is_some_and(|c| c.sheet == sheet)
            })
            .cloned()
            .collect(),
        drawn_wires: project
            .drawn_wires
            .iter()
            .filter(|w| project.schematic_drawn_wire_page(w) == sheet)
            .cloned()
            .collect(),
        labels: project
            .labels
            .iter()
            .filter(|l| project.schematic_label_page(l) == sheet)
            .cloned()
            .collect(),
        library: project.library.clone(),
    };
    if block.components.is_empty() {
        return Err("sheet has no template components".into());
    }
    let body = serde_json::to_string_pretty(&block).map_err(|e| e.to_string())?;
    zip_bytes(&[("block.json".into(), body.into_bytes())])
}

/// Read a design block archive written by `design_block_zip`.
pub fn design_block_read(bytes: &[u8]) -> Result<DesignBlock, String> {
    let eocd = bytes
        .windows(22)
        .rposition(|w| w.starts_with(b"PK\x05\x06"))
        .ok_or_else(|| "not a design block archive: no archive directory".to_string())?;
    let read_u16 = |at: usize| -> u16 { u16::from_le_bytes([bytes[at], bytes[at + 1]]) };
    let read_u32 = |at: usize| -> u32 {
        u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
    };
    let entries = read_u16(eocd + 10) as usize;
    let mut at = read_u32(eocd + 16) as usize;
    let mut block: Option<&[u8]> = None;
    for _ in 0..entries {
        if !bytes[at..].starts_with(b"PK\x01\x02") || at + 46 > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let size = read_u32(at + 20) as usize;
        let name_len = read_u16(at + 28) as usize;
        let extra_len = read_u16(at + 30) as usize;
        let comment_len = read_u16(at + 32) as usize;
        let local_at = read_u32(at + 42) as usize;
        if name_len == 0 || at + 46 + name_len > bytes.len() {
            return Err("corrupt archive directory entry".into());
        }
        let name = &bytes[at + 46..at + 46 + name_len];
        if name == b"block.json" {
            if local_at + 30 > bytes.len() || !bytes[local_at..].starts_with(b"PK\x03\x04") {
                return Err("corrupt archive entry header".into());
            }
            let local_name = read_u16(local_at + 26) as usize;
            let local_extra = read_u16(local_at + 28) as usize;
            if local_at + 30 + local_name > bytes.len()
                || &bytes[local_at + 30..local_at + 30 + local_name] != name
            {
                return Err("archive entry headers disagree about the name".into());
            }
            let data_at = local_at + 30 + local_name + local_extra;
            if data_at + size > bytes.len() {
                return Err("archive entry runs past the end of the file".into());
            }
            block = Some(&bytes[data_at..data_at + size]);
        }
        at += 46 + name_len + extra_len + comment_len;
    }
    let block = block.ok_or_else(|| "archive holds no block.json".to_string())?;
    let text = std::str::from_utf8(block).map_err(|_| "block.json is not UTF-8".to_string())?;
    let parsed: DesignBlock =
        serde_json::from_str(text).map_err(|e| format!("block.json is invalid: {e}"))?;
    if parsed.format != "pcbcraft-block" || parsed.version != 1 {
        return Err("unsupported design block format".into());
    }
    if parsed.sheet.name.is_empty() || parsed.components.is_empty() {
        return Err("design block is empty".into());
    }
    Ok(parsed)
}

/// A small vector PDF writer: the drawing is collected as path and text
/// operations in page space (PostScript points, origin bottom left) and
/// assembled into a one-page document without any external dependency.
pub(crate) struct PdfPage {
    pub(crate) ops: String,
    count: usize,
    scale: f64,
    origin_x: f64,
    origin_y: f64,
    /// True emits PDF font resources; false emits PostScript font setup.
    pub(crate) pdf_font: bool,
}
/// Any surface that can receive the shared view drawing: path outlines,
/// circles and text, in millimetre design coordinates.
///
/// # Implementations
/// - crates/io/src/lib.rs
/// - crates/io/src/drawing_frame.rs
/// - crates/io/src/assembly_drawing.rs
/// - crates/io/src/fab_drawing.rs
pub trait DrawPage {
    fn path(&mut self, points: &[Point], rgb: [f64; 3], w: f64, fill: bool) -> Result<(), String>;
    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String>;
    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String>;
    /// Draw text turned clockwise on screen about `at`, the anchor corner.
    fn text_turned(
        &mut self,
        at: Point,
        size: f64,
        rgb: [f64; 3],
        value: &str,
        clockwise_deg: f64,
    ) -> Result<(), String> {
        let _ = clockwise_deg;
        self.text(at, size, rgb, value)
    }
}
/// Contract: crates/io/src/lib.rs
impl DrawPage for PdfPage {
    fn path(&mut self, points: &[Point], rgb: [f64; 3], w: f64, fill: bool) -> Result<(), String> {
        PdfPage::path(self, points, rgb, w, fill)
    }
    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String> {
        PdfPage::circle(self, center, radius, rgb, w, fill)
    }
    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String> {
        PdfPage::text(self, at, size, rgb, value)
    }
    fn text_turned(
        &mut self,
        at: Point,
        size: f64,
        rgb: [f64; 3],
        value: &str,
        clockwise_deg: f64,
    ) -> Result<(), String> {
        PdfPage::text_turned(self, at, size, rgb, value, clockwise_deg)
    }
}
const PDF_MAX_OPS: usize = 20_000;
const PDF_K: f64 = 72.0 / 25.4;
/// Ascender height as a fraction of em size for the embedded PDF Helvetica font.
const PDF_TEXT_ASCENT_EM: f64 = 0.718;

/// PDF user-space text-matrix origin when `at` is the top-left anchor corner.
fn pdf_text_left_top_matrix_origin(
    anchor_user: (f64, f64),
    size_mm: f64,
    page_scale: f64,
    clockwise_deg: f64,
) -> (f64, f64) {
    let ascent = size_mm * PDF_TEXT_ASCENT_EM * PDF_K * page_scale;
    let alpha = (-clockwise_deg).to_radians();
    let (sin, cos) = alpha.sin_cos();
    (anchor_user.0 + sin * ascent, anchor_user.1 - cos * ascent)
}

impl PdfPage {
    pub(crate) fn new() -> Self {
        PdfPage {
            ops: String::new(),
            count: 0,
            scale: 1.0,
            origin_x: 0.0,
            origin_y: 0.0,
            pdf_font: true,
        }
    }
    fn fit(&mut self, min: Point, max: Point) {
        self.fit_to(842.0, 595.0, 28.0, min, max);
    }
    pub(crate) fn fit_to(&mut self, page_w: f64, page_h: f64, margin: f64, min: Point, max: Point) {
        let design_w = (max.x - min.x).max(1.0);
        let design_h = (max.y - min.y).max(1.0);
        let fit_w = (page_w - 2.0 * margin) / (design_w * PDF_K);
        let fit_h = (page_h - 2.0 * margin) / (design_h * PDF_K);
        self.scale = fit_w.min(fit_h).clamp(0.02, 4.0);
        let draw_w = design_w * PDF_K * self.scale;
        let draw_h = design_h * PDF_K * self.scale;
        self.origin_x = (page_w - draw_w) / 2.0 - min.x * PDF_K * self.scale;
        self.origin_y = (page_h + draw_h) / 2.0 + min.y * PDF_K * self.scale;
    }
    fn at(&self, p: Point) -> (f64, f64) {
        (
            self.origin_x + p.x * PDF_K * self.scale,
            self.origin_y - p.y * PDF_K * self.scale,
        )
    }
    fn n(v: f64) -> String {
        format!("{:.3}", v + 0.0)
    }
    fn escape(s: &str) -> String {
        let ascii: String = s
            .chars()
            .map(|c| {
                if c.is_ascii_graphic() || c == ' ' {
                    c
                } else {
                    '?'
                }
            })
            .collect();
        ascii
            .replace('\\', r"\\")
            .replace('(', r"\(")
            .replace(')', r"\)")
    }
    pub(crate) fn op(&mut self, text: &str) -> Result<(), String> {
        self.count += 1;
        if self.count > PDF_MAX_OPS {
            return Err("the drawing is too complex for one PDF page".into());
        }
        self.ops.push_str(text);
        self.ops.push('\n');
        Ok(())
    }
    pub(crate) fn color(&mut self, rgb: [f64; 3], stroke: bool) -> Result<(), String> {
        let [r, g, b] = rgb;
        self.op(&format!(
            "{} {} {} {}",
            Self::n(r),
            Self::n(g),
            Self::n(b),
            if stroke { "RG" } else { "rg" }
        ))
    }
    fn width(&mut self, w: f64) -> Result<(), String> {
        self.op(&format!("{} w", Self::n((w * PDF_K * self.scale).max(0.2))))
    }
    /// Trace a polyline subpath; `close` connects the last point to the first.
    fn subpath(&mut self, points: &[Point], close: bool) -> Result<(), String> {
        if points.len() < 2 {
            return Ok(());
        }
        let (x, y) = self.at(points[0]);
        self.op(&format!("{} {} m", Self::n(x), Self::n(y)))?;
        for p in &points[1..] {
            let (x, y) = self.at(*p);
            self.op(&format!("{} {} l", Self::n(x), Self::n(y)))?;
        }
        if close {
            self.op("h")?;
        }
        Ok(())
    }
    fn path(&mut self, points: &[Point], rgb: [f64; 3], w: f64, fill: bool) -> Result<(), String> {
        if points.len() < 2 {
            return Ok(());
        }
        self.color(rgb, true)?;
        self.color(rgb, false)?;
        self.width(w)?;
        self.subpath(points, true)?;
        self.op(if fill { "B" } else { "S" })
    }
    /// A circle approximated by four cubic Bézier quarters.
    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String> {
        const C: f64 = 0.552_284_749_8;
        self.color(rgb, true)?;
        self.color(rgb, false)?;
        self.width(w)?;
        let (x, y) = self.at(Point::new(center.x - radius, center.y));
        self.op(&format!("{} {} m", Self::n(x), Self::n(y)))?;
        let k = radius * C;
        let arcs = [
            (
                Point::new(center.x - radius, center.y + k),
                Point::new(center.x - k, center.y + radius),
                Point::new(center.x, center.y + radius),
            ),
            (
                Point::new(center.x + k, center.y + radius),
                Point::new(center.x + radius, center.y + k),
                Point::new(center.x + radius, center.y),
            ),
            (
                Point::new(center.x + radius, center.y - k),
                Point::new(center.x + k, center.y - radius),
                Point::new(center.x, center.y - radius),
            ),
            (
                Point::new(center.x - k, center.y - radius),
                Point::new(center.x - radius, center.y - k),
                Point::new(center.x - radius, center.y),
            ),
        ];
        for (c1, c2, end) in arcs {
            let (x1, y1) = self.at(c1);
            let (x2, y2) = self.at(c2);
            let (x3, y3) = self.at(end);
            self.op(&format!(
                "{} {} {} {} {} {} c",
                Self::n(x1),
                Self::n(y1),
                Self::n(x2),
                Self::n(y2),
                Self::n(x3),
                Self::n(y3)
            ))?;
        }
        self.op("h")?;
        self.op(if fill { "B" } else { "S" })
    }
    fn pdf_font_ops(&self, size: f64) -> String {
        if self.pdf_font {
            format!(
                "/F1 {} Tf",
                Self::n((size * PDF_K * self.scale).clamp(4.0, 72.0))
            )
        } else {
            format!(
                "/Helvetica findfont {} scalefont setfont",
                Self::n((size * PDF_K * self.scale).clamp(4.0, 72.0))
            )
        }
    }
    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String> {
        if value.is_empty() {
            return Ok(());
        }
        let (x, y) = self.at(at);
        let font = self.pdf_font_ops(size);
        self.color(rgb, false)?;
        self.op(&format!(
            "BT {font} {} {} Td ({}) Tj ET",
            Self::n(x),
            Self::n(y),
            Self::escape(value),
        ))
    }
    fn text_turned(
        &mut self,
        at: Point,
        size: f64,
        rgb: [f64; 3],
        value: &str,
        clockwise_deg: f64,
    ) -> Result<(), String> {
        if value.is_empty() {
            return Ok(());
        }
        let anchor_user = self.at(at);
        let (x, y) = pdf_text_left_top_matrix_origin(anchor_user, size, self.scale, clockwise_deg);
        let font = self.pdf_font_ops(size);
        self.color(rgb, false)?;
        if clockwise_deg.abs() < 1e-9 {
            return self.op(&format!(
                "BT {font} {} {} Td ({}) Tj ET",
                Self::n(x),
                Self::n(y),
                Self::escape(value),
            ));
        }
        let alpha = (-clockwise_deg).to_radians();
        let (sin, cos) = alpha.sin_cos();
        self.op(&format!(
            "BT {font} {} {} {} {} {} {} Tm ({}) Tj ET",
            Self::n(cos),
            Self::n(sin),
            Self::n(-sin),
            Self::n(cos),
            Self::n(x),
            Self::n(y),
            Self::escape(value),
        ))
    }
}

#[cfg(test)]
impl PdfPage {
    fn fit_project_view(&mut self, project: &Project, view: &str) {
        let content_bounds = vector_plot_content_bounds(project, view);
        if let Some(layout) = uses_drawing_frame(project, view)
            .then(|| drawing_frame_layout(project, 0, content_bounds.0, content_bounds.1))
        {
            self.fit_to(
                layout.width_mm * PDF_K,
                layout.height_mm * PDF_K,
                0.0,
                Point::new(0.0, 0.0),
                Point::new(layout.width_mm, layout.height_mm),
            );
        } else {
            self.fit(content_bounds.0, content_bounds.1);
        }
    }

    fn design_anchor_on_page(&self, project: &Project, view: &str, anchor: Point) -> Point {
        let content_bounds = vector_plot_content_bounds(project, view);
        if let Some(layout) = uses_drawing_frame(project, view)
            .then(|| drawing_frame_layout(project, 0, content_bounds.0, content_bounds.1))
        {
            let (origin, scale) =
                content_plot_transform(&layout, content_bounds.0, content_bounds.1);
            Point::new(origin.x + anchor.x * scale, origin.y + anchor.y * scale)
        } else {
            anchor
        }
    }

    fn plot_scale(&self) -> f64 {
        self.scale
    }

    fn user_at(&self, p: Point) -> (f64, f64) {
        self.at(p)
    }
}

/// Draw one library graphic at a position.
fn pdf_graphic(
    page: &mut impl DrawPage,
    g: &pcbcraft_library::Graphic,
    spin: impl Fn(Point) -> Point,
) -> Result<(), String> {
    if let pcbcraft_library::Graphic::Text {
        position,
        size,
        text,
        ..
    } = g
    {
        return page.text(spin(*position), size.y, [0.0, 0.0, 0.0], text);
    }
    let points: Vec<Point> = g.path_points().iter().map(|p| spin(*p)).collect();
    let (width, fill, layer) = graphic_style(g);
    let [r8, g8, b8] = layer_color(layer).1;
    let rgb = [r8 as f64 / 255.0, g8 as f64 / 255.0, b8 as f64 / 255.0];
    page.path(&points, rgb, width, fill)
}

/// Draw one project graphic (free board or schematic artwork).
fn pdf_project_graphic(page: &mut impl DrawPage, g: &pcbcraft_doc::Graphic) -> Result<(), String> {
    if g.shape == "text" {
        let anchor = g.points.first().copied().unwrap_or_default();
        return page.text_turned(
            anchor,
            g.width.max(1.0),
            [0.0, 0.0, 0.0],
            &g.text,
            project_graphic_text_turn(g),
        );
    }
    let points = g.outline().unwrap_or_else(|| g.points.clone());
    page.path(&points, [0.1, 0.45, 0.35], g.width.min(0.4), false)
}

/// Names every view the vector writers share through `pdf_draw`.
pub fn drawing_views() -> [&'static str; 5] {
    ["pcb", "schematic", "assembly-top", "assembly-bottom", "fab"]
}

fn vector_plot_view_allowed(view: &str) -> bool {
    matches!(view, "pcb" | "schematic" | "fab") || assembly_drawing::view_is_assembly(view)
}

fn vector_plot_content_bounds(p: &Project, view: &str) -> (Point, Point) {
    if assembly_drawing::view_is_assembly(view) {
        assembly_drawing::page_bounds(p, view)
    } else {
        preview_bounds(p, view)
    }
}

/// Render one view of the design onto the page.
pub(crate) fn pdf_draw(page: &mut impl DrawPage, p: &Project, view: &str) -> Result<(), String> {
    if assembly_drawing::view_is_assembly(view) {
        return assembly_drawing::draw(page, p, view);
    }
    let front = [0.85, 0.25, 0.15];
    let back = [0.2, 0.45, 0.8];
    let copper_edge = [0.0, 0.0, 0.0];
    let pad_gold = [0.72, 0.55, 0.15];
    let ink = [0.05, 0.05, 0.05];
    let wire_green = [0.0, 0.45, 0.35];
    if view == "pcb" {
        match &p.board.outline {
            Some(o) => page.path(o, copper_edge, 0.2, true)?,
            None => {
                let rect = [
                    Point::new(0.0, 0.0),
                    Point::new(p.board.width, 0.0),
                    Point::new(p.board.width, p.board.height),
                    Point::new(0.0, p.board.height),
                ];
                page.path(&rect, copper_edge, 0.2, true)?;
            }
        }
        for c in &p.board.cutouts {
            match c.as_circle() {
                Some((center, radius)) => {
                    page.circle(center, radius, [1.0, 1.0, 1.0], 0.1, true)?
                }
                None => page.path(
                    &c.ring(pcbcraft_doc::CUTOUT_CHORD_ERROR),
                    [1.0, 1.0, 1.0],
                    0.1,
                    true,
                )?,
            }
        }
        for z in &p.board.zones {
            let rgb = if z.layer == pcbcraft_doc::Layer::Front {
                front
            } else {
                back
            };
            page.path(&z.outline, rgb, 0.1, z.filled)?;
            for cut in &z.cutouts {
                page.path(cut, rgb, 0.1, false)?;
            }
        }
        for t in &p.board.tracks {
            let rgb = if t.layer == pcbcraft_doc::Layer::Front {
                front
            } else {
                back
            };
            match t.curve() {
                Some(arc) => {
                    let mut points = vec![t.start];
                    let steps = 24;
                    for i in 1..steps {
                        let f = i as f64 / steps as f64;
                        points.push(arc.point_at(f));
                    }
                    points.push(t.end);
                    page.path(&points, rgb, t.width, false)?;
                }
                None => page.path(&[t.start, t.end], rgb, t.width, false)?,
            }
        }
        for v in &p.board.vias {
            page.circle(v.position, v.diameter / 2.0, front, 0.05, true)?;
            if v.drill > 0.0 {
                page.circle(v.position, v.drill / 2.0, [1.0, 1.0, 1.0], 0.0, true)?;
            }
        }
        for t in &p.board.texts {
            let rgb = if t.layer == pcbcraft_doc::Layer::Front {
                ink
            } else {
                [0.2, 0.35, 0.6]
            };
            page.text(t.position, t.size.max(1.0), rgb, &board_text(p, t))?;
        }
        for d in &p.board.datums {
            let at = p.datum_position(d);
            let mark = [0.0, 0.5, 0.0];
            page.circle(at, 1.0, mark, 0.1, false)?;
            page.path(
                &[Point::new(at.x - 1.5, at.y), Point::new(at.x + 1.5, at.y)],
                mark,
                0.1,
                false,
            )?;
            page.path(
                &[Point::new(at.x, at.y - 1.5), Point::new(at.x, at.y + 1.5)],
                mark,
                0.1,
                false,
            )?;
            page.text(Point::new(at.x + 1.5, at.y + 1.5), 1.5, mark, &d.name)?;
        }
        for g in p.graphics.iter().filter(|g| g.layer == "board") {
            pdf_project_graphic(page, g)?;
        }
        for f in &p.board.footprints {
            if let Some(library) = p
                .component(f.component)
                .and_then(|c| c.library_footprint.as_ref())
            {
                for g in &library.definition.graphics {
                    let layer = match g {
                        pcbcraft_library::Graphic::Line { layer, .. }
                        | pcbcraft_library::Graphic::Rectangle { layer, .. }
                        | pcbcraft_library::Graphic::Circle { layer, .. }
                        | pcbcraft_library::Graphic::Arc { layer, .. }
                        | pcbcraft_library::Graphic::Polyline { layer, .. }
                        | pcbcraft_library::Graphic::Text { layer, .. } => layer.as_str(),
                    };
                    let mut g = g.clone();
                    if let pcbcraft_library::Graphic::Text { text, .. } = &mut g
                        && let Some(c) = p.component(f.component)
                    {
                        *text = text
                            .replace("${REFERENCE}", &c.reference)
                            .replace("${VALUE}", &c.value)
                            .replace("%R", &c.reference)
                            .replace("%V", &c.value);
                    }
                    let mirror_local = f.board_side() == pcbcraft_doc::Layer::Back
                        && (layer.starts_with('F') || layer.starts_with('B'));
                    pdf_graphic(page, &g, |local| {
                        let local = if mirror_local {
                            Point::new(-local.x, local.y)
                        } else {
                            local
                        };
                        f.place(local)
                    })?;
                }
            }
            for pad in &f.pads {
                let points: Vec<Point> = pad
                    .outline_points()
                    .into_iter()
                    .map(|pos| f.place(pos))
                    .collect();
                page.path(&points, pad_gold, 0.0, true)?;
                let drill: Vec<Point> = pad
                    .drill_outline_points()
                    .into_iter()
                    .map(|pos| f.place(pos))
                    .collect();
                if !drill.is_empty() {
                    page.path(&drill, [1.0, 1.0, 1.0], 0.0, true)?;
                }
            }
            if let Some(c) = p.component(f.component) {
                let (min, max) = footprint_bounds(p, f);
                let label_x = (min.x + max.x) / 2.0;
                for (label, y) in [(&c.reference, min.y - 1.2), (&c.value, max.y + 1.2)] {
                    let point = f.place(Point::new(label_x, y));
                    page.text(point, 1.0, ink, label)?;
                }
            }
        }
    } else {
        for w in &p.wires {
            if let Some(path) = p.wire_path(w) {
                page.path(&path, wire_green, 0.2, false)?;
            }
        }
        for w in &p.drawn_wires {
            page.path(&w.points, wire_green, 0.2, false)?;
        }
        for g in p.graphics.iter().filter(|g| g.layer == "schematic") {
            pdf_project_graphic(page, g)?;
        }
        for l in &p.labels {
            if l.kind == "junction" {
                page.circle(l.position, 0.35, wire_green, 0.0, true)?;
            } else {
                page.text(l.position, 1.5, ink, &label_text(l, p.net_name(l.net)))?;
            }
        }
        for fc in &p.no_connects {
            if let Some(point) = p.pin_position(&fc.pin) {
                page.path(
                    &[
                        Point::new(point.x - 0.6, point.y - 0.6),
                        Point::new(point.x + 0.6, point.y + 0.6),
                    ],
                    front,
                    0.25,
                    false,
                )?;
                page.path(
                    &[
                        Point::new(point.x - 0.6, point.y + 0.6),
                        Point::new(point.x + 0.6, point.y - 0.6),
                    ],
                    front,
                    0.25,
                    false,
                )?;
            }
        }
        for c in p.components.iter().flat_map(|c| c.schematic_views()) {
            if let Some(library) = &c.library_symbol {
                for g in library
                    .definition
                    .graphics
                    .iter()
                    .filter(|g| (g.unit == 0 || g.unit == library.unit) && g.body_style <= 1)
                {
                    pdf_graphic(page, &g.primitive, |local| {
                        c.position.offset(local.rotate(-c.rotation))
                    })?;
                }
                for pin in library.definition.pins.iter().filter(|pin| {
                    (pin.unit == 0 && library.unit == 1 || pin.unit == library.unit)
                        && pin.body_style <= 1
                }) {
                    let angle = pin.angle.to_radians();
                    let local_end = pin.position.offset(Point::new(
                        pin.length * angle.cos(),
                        -pin.length * angle.sin(),
                    ));
                    let start = c.position.offset(pin.position.rotate(-c.rotation));
                    let end = c.position.offset(local_end.rotate(-c.rotation));
                    page.path(&[start, end], ink, 0.15, false)?;
                    page.text(start, 0.9, ink, &pin.number)?;
                }
            } else {
                let box_points = [
                    Point::new(-3.0, -1.5),
                    Point::new(3.0, -1.5),
                    Point::new(3.0, 1.5),
                    Point::new(-3.0, 1.5),
                ];
                let body: Vec<Point> = box_points
                    .iter()
                    .map(|p| c.position.offset(p.rotate(-c.rotation)))
                    .collect();
                page.path(&body, ink, 0.15, false)?;
                for stub in [[-5.0, -3.0], [3.0, 5.0]] {
                    let a = c
                        .position
                        .offset(Point::new(stub[0], 0.0).rotate(-c.rotation));
                    let b = c
                        .position
                        .offset(Point::new(stub[1], 0.0).rotate(-c.rotation));
                    page.path(&[a, b], ink, 0.2, false)?;
                }
            }
            page.text(
                Point::new(c.position.x, c.position.y - 3.0),
                1.5,
                ink,
                &format!("{} {}", c.reference, c.value),
            )?;
        }
    }
    Ok(())
}

/// Wrap one page content stream as a single-page PDF document.
pub(crate) fn pdf_bytes_from_ops(
    ops: String,
    page_w_pt: f64,
    page_h_pt: f64,
) -> Result<Vec<u8>, String> {
    let content = ops.as_bytes();
    let mut pdf: Vec<u8> = Vec::new();
    let mut offsets = [0u32; 5];
    pdf.extend_from_slice(b"%PDF-1.4\n");
    let page_obj = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>",
        PdfPage::n(page_w_pt),
        PdfPage::n(page_h_pt)
    );
    for (index, body) in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        page_obj,
        format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            String::from_utf8_lossy(content)
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ]
    .iter()
    .enumerate()
    {
        offsets[index] = pdf.len() as u32;
        pdf.extend_from_slice(format!("{} 0 obj\n{}\nendobj\n", index + 1, body).as_bytes());
    }
    let xref_at = pdf.len() as u32;
    pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets.iter() {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    Ok(pdf)
}

fn pdf_literal_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' | '(' | ')' => {
                out.push('\\');
                out.push(ch);
            }
            _ if ch.is_ascii() => out.push(ch),
            _ => {}
        }
    }
    out
}

/// Export the design as a one-page vector PDF document, in bytes.
pub fn pdf_document(p: &Project, view: &str) -> Result<Vec<u8>, String> {
    p.validate()?;
    if !vector_plot_view_allowed(view) {
        return Err("view must be pcb, schematic, assembly-top, assembly-bottom, or fab".into());
    }
    if view == "fab" {
        return fab_drawing_pdf(p);
    }
    let content_bounds = vector_plot_content_bounds(p, view);
    let frame_layout = uses_drawing_frame(p, view)
        .then(|| drawing_frame_layout(p, 0, content_bounds.0, content_bounds.1));
    let (page_w_pt, page_h_pt) = frame_layout.as_ref().map_or((842.0, 595.0), |layout| {
        (layout.width_mm * PDF_K, layout.height_mm * PDF_K)
    });
    let mut page = PdfPage::new();
    if let Some(ref layout) = frame_layout {
        page.fit_to(
            page_w_pt,
            page_h_pt,
            0.0,
            Point::new(0.0, 0.0),
            Point::new(layout.width_mm, layout.height_mm),
        );
    } else {
        page.fit(content_bounds.0, content_bounds.1);
    }
    page.color([1.0, 1.0, 1.0], false)?;
    page.op(&format!(
        "0 0 {} {} re f",
        PdfPage::n(page_w_pt),
        PdfPage::n(page_h_pt)
    ))?;
    if let Some(ref layout) = frame_layout {
        render_framed_view(
            &mut page,
            p,
            view,
            layout,
            content_bounds.0,
            content_bounds.1,
        )?;
    } else {
        pdf_draw(&mut page, p, view)?;
    }
    pdf_bytes_from_ops(page.ops, page_w_pt, page_h_pt)
}

/// One-page PDF whose body is plain text lines (compliance report export).
pub fn pdf_plain_text_document(body: &str) -> Result<Vec<u8>, String> {
    const MAX_LINES: usize = 500;
    let mut stream = String::from("BT /F1 9 Tf 72 750 Td ");
    for (index, line) in body.lines().take(MAX_LINES).enumerate() {
        if index > 0 {
            stream.push_str("0 -12 Td ");
        }
        stream.push('(');
        stream.push_str(&pdf_literal_escape(line));
        stream.push_str(") Tj ");
    }
    stream.push_str("ET");
    let content = stream.as_bytes();
    let mut pdf: Vec<u8> = Vec::new();
    let mut offsets = [0u32; 5];
    pdf.extend_from_slice(b"%PDF-1.4\n");
    for (index, body_obj) in [
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 842 595] /Resources << /Font << /F1 5 0 R >> >> /Contents 4 0 R >>".to_string(),
        format!(
            "<< /Length {} >>\nstream\n{}endstream",
            content.len(),
            String::from_utf8_lossy(content)
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_string(),
    ]
    .iter()
    .enumerate()
    {
        offsets[index] = pdf.len() as u32;
        pdf.extend_from_slice(
            format!("{} 0 obj\n{}\nendobj\n", index + 1, body_obj)
                .as_bytes(),
        );
    }
    let xref_at = pdf.len() as u32;
    pdf.extend_from_slice(b"xref\n0 5\n0000000000 65535 f \n");
    for offset in offsets.iter() {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_at}\n%%EOF\n").as_bytes(),
    );
    Ok(pdf)
}

/// Draw one view as a standalone PostScript document: the same path, circle
/// and text operations the PDF writer emits, wrapped in a PostScript header
/// with a letter-size landscape page box and closed by showpage.
pub fn postscript(p: &Project, view: &str) -> Result<String, String> {
    p.validate()?;
    if view == "fab" {
        return fab_drawing::fab_postscript(p);
    }
    if !vector_plot_view_allowed(view) {
        return Err("view must be pcb, schematic, assembly-top, or assembly-bottom".into());
    }
    let content_bounds = vector_plot_content_bounds(p, view);
    let frame_layout = uses_drawing_frame(p, view)
        .then(|| drawing_frame_layout(p, 0, content_bounds.0, content_bounds.1));
    let mut page = PdfPage::new();
    page.pdf_font = false;
    let (page_w, page_h, margin) = frame_layout
        .as_ref()
        .map_or((792.0, 612.0, 36.0), |layout| {
            (layout.width_mm * PDF_K, layout.height_mm * PDF_K, 0.0)
        });
    if let Some(ref layout) = frame_layout {
        page.fit_to(
            page_w,
            page_h,
            margin,
            Point::new(0.0, 0.0),
            Point::new(layout.width_mm, layout.height_mm),
        );
    } else {
        page.fit_to(792.0, 612.0, 36.0, content_bounds.0, content_bounds.1);
    }
    page.color([1.0, 1.0, 1.0], false)?;
    page.op(&format!(
        "0 0 {} {} re f",
        PdfPage::n(page_w),
        PdfPage::n(page_h)
    ))?;
    if let Some(ref layout) = frame_layout {
        render_framed_view(
            &mut page,
            p,
            view,
            layout,
            content_bounds.0,
            content_bounds.1,
        )?;
    } else {
        pdf_draw(&mut page, p, view)?;
    }
    let title = if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    };
    Ok(format!(
        "%!PS-Adobe-3.0\n%%Title: PCBCraft {view} view of {title}\n%%BoundingBox: 0 0 792 612\n%%Pages: 1\n%%EndComments\n%%Page: 1 1\n{}showpage\n%%EOF\n",
        page.ops
    ))
}

/// Page surface for a pen plotter: every path becomes one pen-up move and
/// one pen-down polyline in plotter units, circles become 32-segment
/// polygons, fills plot as outlines and text becomes a box of its own
/// approximate width so label positions still reach the paper.
pub(crate) struct Hpgl {
    pub(crate) body: String,
    ops: usize,
    scale: f64,
    ox: f64,
    oy: f64,
}
impl Hpgl {
    pub(crate) fn new() -> Self {
        Self {
            body: String::new(),
            ops: 0,
            scale: 1.0,
            ox: 0.0,
            oy: 0.0,
        }
    }
    pub(crate) fn fit(&mut self, min: Point, max: Point) {
        let w = (max.x - min.x).max(0.001);
        let h = (max.y - min.y).max(0.001);
        self.scale = (950.0 / w).min(700.0 / h);
        self.ox = 25.0 - min.x * self.scale;
        self.oy = 25.0 - min.y * self.scale;
    }
    fn xy(&self, x: f64, y: f64) -> (i64, i64) {
        (
            (x * self.scale + self.ox).round() as i64,
            (y * self.scale + self.oy).round() as i64,
        )
    }
}
/// Contract: crates/io/src/lib.rs
impl DrawPage for Hpgl {
    fn path(
        &mut self,
        points: &[Point],
        _rgb: [f64; 3],
        _w: f64,
        _fill: bool,
    ) -> Result<(), String> {
        self.ops += 1;
        if self.ops > 20_000 {
            return Err("plot file exceeds the pen-move limit".into());
        }
        if points.len() < 2 {
            return Ok(());
        }
        let pts: Vec<(i64, i64)> = points.iter().map(|q| self.xy(q.x, q.y)).collect();
        let rest: Vec<String> = pts[1..].iter().map(|(x, y)| format!("{x},{y}")).collect();
        self.body.push_str(&format!(
            "PU{},{};PD{};\n",
            pts[0].0,
            pts[0].1,
            rest.join(",")
        ));
        Ok(())
    }
    fn circle(
        &mut self,
        center: Point,
        radius: f64,
        rgb: [f64; 3],
        w: f64,
        fill: bool,
    ) -> Result<(), String> {
        let ring: Vec<Point> = (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / 32.0;
                Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
            })
            .collect();
        self.path(&ring, rgb, w, fill)
    }
    fn text(&mut self, at: Point, size: f64, rgb: [f64; 3], value: &str) -> Result<(), String> {
        let w = size * 0.62 * value.chars().count().max(1) as f64;
        let box_points = [
            at,
            Point::new(at.x + w, at.y),
            Point::new(at.x + w, at.y + size),
            Point::new(at.x, at.y + size),
            at,
        ];
        self.path(&box_points, rgb, size * 0.1, false)
    }
}

/// Draw one view as an HP-GL pen plotter file that a classic vector plotter
/// can run directly, with copper, pads, zones and text label boxes reduced
/// to pen moves.
pub fn hpgl_plot(p: &Project, view: &str) -> Result<String, String> {
    p.validate()?;
    if view == "fab" {
        return fab_drawing::fab_hpgl(p);
    }
    if !vector_plot_view_allowed(view) {
        return Err("view must be pcb, schematic, assembly-top, or assembly-bottom".into());
    }
    let content_bounds = vector_plot_content_bounds(p, view);
    let frame_layout = uses_drawing_frame(p, view)
        .then(|| drawing_frame_layout(p, 0, content_bounds.0, content_bounds.1));
    let mut page = Hpgl::new();
    if let Some(ref layout) = frame_layout {
        page.fit(
            Point::new(0.0, 0.0),
            Point::new(layout.width_mm, layout.height_mm),
        );
    } else {
        page.fit(content_bounds.0, content_bounds.1);
    }
    if let Some(ref layout) = frame_layout {
        render_framed_view(
            &mut page,
            p,
            view,
            layout,
            content_bounds.0,
            content_bounds.1,
        )?;
    } else {
        pdf_draw(&mut page, p, view)?;
    }
    Ok(format!("IN;SP1;\n{}PU;\n", page.body))
}

/// An ODB++ style board package: a stored ZIP holding one job tree with a
/// layer matrix, polygon pad symbols, per-layer copper features and placed
/// components with their pad stacks, written without any compression
/// dependency.
pub fn odb_package(p: &Project) -> Result<Vec<u8>, String> {
    p.validate()?;
    fab_layers::ensure_odb_features_stems_distinct(p)?;
    const MAX_FEATURES: usize = 100_000;
    const MAX_SYMBOLS: usize = 256;
    const MAX_COMPONENTS: usize = 5_000;
    let folded: String = p
        .name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    let mut job = folded.trim_matches('_').to_string();
    job.truncate(24);
    if job.is_empty() {
        job = "board".into();
    }
    let mirror = |x: f64, back: bool| -> f64 { if back { -x } else { x } };
    let spin = |rotation: f64, back: bool| -> f64 {
        if back {
            (180.0 + rotation).rem_euclid(360.0)
        } else {
            (-rotation).rem_euclid(360.0)
        }
    };
    let um = |v: f64| (v.max(0.001) * 1_000.0).round() as u64;
    let mut symbols: BTreeMap<String, Vec<(f64, f64)>> = BTreeMap::new();
    let mut symbol = |name: String, w: f64, h: f64, round: bool| -> Result<String, String> {
        if symbols.contains_key(&name) {
            return Ok(name);
        }
        if symbols.len() >= MAX_SYMBOLS {
            return Err("odb export needs more than 256 distinct pad shapes".into());
        }
        let points = if round {
            (0..16)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / 16.0;
                    (w / 2.0 * a.cos(), h / 2.0 * a.sin())
                })
                .collect()
        } else {
            vec![
                (-w / 2.0, -h / 2.0),
                (w / 2.0, -h / 2.0),
                (w / 2.0, h / 2.0),
                (-w / 2.0, h / 2.0),
            ]
        };
        symbols.insert(name.clone(), points);
        Ok(name)
    };
    struct Feat {
        body: String,
        ops: usize,
        pos: usize,
    }
    impl Feat {
        fn new() -> Self {
            Self {
                body: String::new(),
                ops: 0,
                pos: 1,
            }
        }
        fn bump(&mut self) -> Result<usize, String> {
            self.ops += 1;
            if self.ops > MAX_FEATURES {
                return Err("odb export exceeds the feature limit".into());
            }
            let pos = self.pos;
            self.pos += 1;
            Ok(pos)
        }
        fn symbol(&mut self, name: &str, x: f64, y: f64, r: f64) -> Result<(), String> {
            let pos = self.bump()?;
            self.body.push_str(&format!(
                "\t.Symbol {name} {pos} P R {x:.6} {y:.6} {r:.3} N\n"
            ));
            Ok(())
        }
        pub(crate) fn line(
            &mut self,
            w: f64,
            x1: f64,
            y1: f64,
            x2: f64,
            y2: f64,
        ) -> Result<(), String> {
            let pos = self.bump()?;
            self.body.push_str(&format!(
                "\t.Line {w:.6} {pos} P R {x1:.6} {y1:.6} {x2:.6} {y2:.6}\n"
            ));
            Ok(())
        }
        pub(crate) fn arc(
            &mut self,
            w: f64,
            from: (f64, f64),
            to: (f64, f64),
            center: (f64, f64),
            cw: bool,
        ) -> Result<(), String> {
            let pos = self.bump()?;
            let (x1, y1) = from;
            let (x2, y2) = to;
            let (cx, cy) = center;
            self.body.push_str(&format!(
                "\t.Arc {w:.6} {pos} P R {x1:.6} {y1:.6} {x2:.6} {y2:.6} {cx:.6} {cy:.6} {}\n",
                u8::from(cw)
            ));
            Ok(())
        }
        fn surface(
            &mut self,
            outline: &[(f64, f64)],
            holes: &[Vec<(f64, f64)>],
        ) -> Result<(), String> {
            let pos = self.bump()?;
            self.ops += outline.len() + holes.iter().map(Vec::len).sum::<usize>();
            if self.ops > MAX_FEATURES {
                return Err("odb export exceeds the feature limit".into());
            }
            self.body
                .push_str(&format!("\t.Surface {pos} P R\n\t\t.BeginPolygon\n"));
            fn ring(body: &mut String, begin: &str, end: &str, points: &[(f64, f64)]) {
                body.push_str(&format!("\t\t.{begin}\n"));
                for (x, y) in points.iter().chain(points.first()) {
                    body.push_str(&format!("\t\t\t{x:.6} {y:.6}\n"));
                }
                body.push_str(&format!("\t\t.{end}\n"));
            }
            ring(&mut self.body, "BeginPolygon", "EndPolygon", outline);
            for hole in holes {
                ring(&mut self.body, "BeginHole", "EndHole", hole);
            }
            self.body.push_str("\tEndSurface\n");
            Ok(())
        }
    }
    let copper_layers = p.copper_layers();
    let mut copper_feats: BTreeMap<String, Feat> = BTreeMap::new();
    for layer in &copper_layers {
        let key = fab_layers::odb_features_key(p, *layer);
        let layer_name = p.layer_name(*layer);
        if copper_feats.contains_key(&key) {
            return Err(format!(
                "odb export cannot map copper layer \"{layer_name}\" to features/{key}: another layer already uses that key"
            ));
        }
        copper_feats.insert(key, Feat::new());
    }
    fn copper_feat<'a>(
        copper_feats: &'a mut BTreeMap<String, Feat>,
        project: &Project,
        layer: pcbcraft_doc::Layer,
    ) -> Result<&'a mut Feat, String> {
        let key = fab_layers::odb_features_key(project, layer);
        copper_feats
            .get_mut(&key)
            .ok_or_else(|| format!("odb copper layer {key} is missing"))
    }
    let mut misc = Feat::new();
    for z in &p.board.zones {
        if !z.filled {
            continue;
        }
        let flip = fab_layers::copper_mirror_for_fabrication(p, z.layer);
        let file = copper_feat(&mut copper_feats, p, z.layer)?;
        let outline: Vec<(f64, f64)> = z.outline.iter().map(|q| (mirror(q.x, flip), q.y)).collect();
        let holes: Vec<Vec<(f64, f64)>> = z
            .cutouts
            .iter()
            .map(|ring| ring.iter().map(|q| (mirror(q.x, flip), q.y)).collect())
            .collect();
        file.surface(&outline, &holes)?;
    }
    for t in &p.board.tracks {
        let flip = fab_layers::copper_mirror_for_fabrication(p, t.layer);
        let file = copper_feat(&mut copper_feats, p, t.layer)?;
        let (x1, y1) = (mirror(t.start.x, flip), t.start.y);
        let (x2, y2) = (mirror(t.end.x, flip), t.end.y);
        if let Some(arc) = t.curve() {
            let cw = if flip {
                arc.sweep > 0.0
            } else {
                arc.sweep < 0.0
            };
            file.arc(
                t.width,
                (x1, y1),
                (x2, y2),
                (mirror(arc.center.x, flip), arc.center.y),
                cw,
            )?;
        } else {
            file.line(t.width, x1, y1, x2, y2)?;
        }
    }
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    if p.board.footprints.len() > MAX_COMPONENTS {
        return Err("odb export exceeds the placed-component limit".into());
    }
    let mut comps_top = String::new();
    let mut comps_bottom = String::new();
    let mut placed = 0usize;
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        let back = f.board_side() == pcbcraft_doc::Layer::Back;
        placed += 1;
        let side = if back {
            &mut comps_bottom
        } else {
            &mut comps_top
        };
        side.push_str(&format!(
            "\t.Component \"{}\" {placed} P R {:.6} {:.6} {:.3} N\n",
            c.reference,
            mirror(f.position.x, back),
            f.position.y,
            spin(f.rotation, back)
        ));
        let package = match &c.library_footprint {
            Some(footprint) => footprint.definition.name.clone(),
            None => c.kind.clone(),
        };
        side.push_str(&format!("\t\t.Package \"{package}\"\n"));
        for (i, pad) in f.pads.iter().enumerate() {
            side.push_str(&format!(
                "\t\t.Feature \"{}\" {} P R {:.6} {:.6} 0.000 A\n\t\tEndFeature\n",
                pad.number,
                i + 1,
                if back { -pad.offset.x } else { pad.offset.x },
                -pad.offset.y
            ));
        }
        side.push_str("\tEndComponent\n");
        for pad in &f.pads {
            let world = f.place(pad.offset);
            let name = match &pad.geometry {
                Some(g) => {
                    let w = um(g.size.x);
                    let h = um(g.size.y);
                    match g.shape.as_str() {
                        "circle" => symbol(format!("C{w}"), g.size.x, g.size.y, true)?,
                        "oval" => symbol(format!("O{w}x{h}"), g.size.x, g.size.y, true)?,
                        "rect" | "roundrect" => {
                            symbol(format!("S{w}x{h}"), g.size.x, g.size.y, false)?
                        }
                        _ => symbol(
                            format!("C{}", um(pad.diameter)),
                            pad.diameter,
                            pad.diameter,
                            true,
                        )?,
                    }
                }
                None => symbol(
                    format!("C{}", um(pad.diameter)),
                    pad.diameter,
                    pad.diameter,
                    true,
                )?,
            };
            for layer in &copper_layers {
                if !fab_layers::pad_on_copper_layer(p, f, pad, *layer) {
                    continue;
                }
                let flip = fab_layers::copper_mirror_for_fabrication(p, *layer);
                let file = copper_feat(&mut copper_feats, p, *layer)?;
                file.symbol(
                    &name,
                    mirror(world.x, flip),
                    world.y,
                    spin(f.rotation, flip),
                )?;
            }
        }
    }
    for v in &p.board.vias {
        let name = symbol(format!("C{}", um(v.diameter)), v.diameter, v.diameter, true)?;
        for layer in p.via_span_layers(v) {
            if !p.via_conducting_layers(v).contains(&layer) {
                continue;
            }
            if p.remove_unused_inner_pads_enabled()
                && !p.copper_layer_is_end(layer)
                && !pcbcraft_doc::fill::plated_item_connected_on_layer(
                    p,
                    v.net,
                    v.position,
                    v.diameter / 2.0,
                    layer,
                )
            {
                continue;
            }
            let flip = fab_layers::copper_mirror_for_fabrication(p, layer);
            let file = copper_feat(&mut copper_feats, p, layer)?;
            file.symbol(&name, mirror(v.position.x, flip), v.position.y, 0.0)?;
        }
    }
    let edge = board_edge_points(p);
    if let Some(first) = edge.last().copied() {
        let mut prev = first;
        for point in &edge {
            misc.line(0.1, prev.0, prev.1, point.0, point.1)?;
            prev = *point;
        }
    }
    for c in &p.board.cutouts {
        let ring = match c.as_circle() {
            Some((center, radius)) => (0..32)
                .map(|i| {
                    let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                    Point::new(center.x + radius * a.cos(), center.y + radius * a.sin())
                })
                .collect(),
            None => c.ring(pcbcraft_doc::CUTOUT_CHORD_ERROR),
        };
        for (from, to) in pcbcraft_geom::polygon_edges(&ring) {
            misc.line(0.1, from.x, from.y, to.x, to.y)?;
        }
    }
    let mut matrix_layers = String::new();
    for (i, layer) in copper_layers.iter().enumerate() {
        let row = i + 1;
        let name = fab_layers::odb_features_key(p, *layer);
        let suffix = fab_layers::odb_layer_suffix(p, *layer);
        matrix_layers.push_str(&format!(
            "\t\t.Layer {name} {suffix} {row} 0 0 Polarity\n\t\t.EndLayer\n"
        ));
    }
    let misc_row = copper_layers.len() + 1;
    matrix_layers.push_str(&format!(
        "\t\t.Layer MISC GML {misc_row} 0 0 Polarity\n\t\t.EndLayer\n"
    ));
    let matrix = format!(
        ".Extract 0\n.Header\n\t.Creator PCBCraft\n\t.Title {job}\n.EndHeader\n.Matrix\n\t.\
         Job {job} 0 1\n\t.Step STEP1 0\n{matrix_layers}\t.EndStep\n.EndMatrix\n"
    );
    let mut symbols_text = String::from("UnitsType=MM\n");
    for (name, points) in &symbols {
        symbols_text.push_str(&format!(".Symbol {name}\n\t.Boundary\n"));
        for (x, y) in points.iter().chain(points.first()) {
            symbols_text.push_str(&format!("\t\t{x:.6} {y:.6}\n"));
        }
        symbols_text.push_str("\t.EndBoundary\n.EndSymbol\n");
    }
    let features = |comment: &str, file: &Feat| -> String {
        format!(
            "UnitsType=MM\n.Features\n\t.Comment {comment}\n{}\t.EndFeatures\n",
            file.body
        )
    };
    let components =
        |body: &str| -> String { format!("UnitsType=MM\n.Components\n{body}\t.EndComponents\n") };
    let mut entries = vec![
        (format!("{job}/matrix/matrix"), matrix.into_bytes()),
        (format!("{job}/symbols/symbols"), symbols_text.into_bytes()),
    ];
    for layer in copper_layers {
        let key = fab_layers::odb_features_key(p, layer);
        let feat = copper_feats
            .get(&key)
            .ok_or_else(|| format!("odb features for {key} are missing"))?;
        let label = fab_layers::copper_fabrication_label(p, layer);
        entries.push((
            format!("{job}/features/{key}"),
            features(&format!("copper on the {label} side"), feat).into_bytes(),
        ));
    }
    entries.push((
        format!("{job}/features/misc"),
        features("board outline and cutouts", &misc).into_bytes(),
    ));
    entries.push((
        format!("{job}/components/top"),
        components(&comps_top).into_bytes(),
    ));
    entries.push((
        format!("{job}/components/bottom"),
        components(&comps_bottom).into_bytes(),
    ));
    zip_entries(&entries)
}

/// A minimal AP214 (STEP) writer. The board outline and every placed pad
/// outline become closed prism solids (each in its own closed shell) in one
/// shape representation. Coordinates are millimetres on the board plane; Z
/// spans the board thickness. Written by hand, no dependency.
const STEP_MAX_ENTITIES: u32 = 60_000;
/// Polygon rings are thinned to at most this many corners so rounded pads
/// stay affordable in one file. Dense board outlines use
/// [`thin_board_outline_for_step`].
const STEP_MAX_RING: usize = 32;
/// Board prism entities per outline vertex with shared edges between faces.
const STEP_BOARD_PRISM_ENTITIES_PER_VERTEX: u32 = 29;
/// Room in one file for headers, pads, parts, and merged vendor bodies.
const STEP_BOARD_NON_OUTLINE_ENTITY_BUDGET: u32 = 25_000;
/// Vertex cap for a board outline in [`Project::validate`].
const STEP_BOARD_MAX_OUTLINE_VERTICES: usize = 64;

type Coords = (f64, f64, f64);

struct PrismEdgeShare<'a> {
    cache: &'a mut HashMap<(u32, u32), u32>,
    use_count: &'a mut HashMap<u32, i32>,
}

struct PrismEdgeSegment {
    v_from: u32,
    v_to: u32,
    p_from: u32,
    p_to: u32,
    c_from: Coords,
    c_to: Coords,
}

struct RingGeom {
    ring: Vec<Point>,
    z0: f64,
    z1: f64,
    bottom_pt: Vec<u32>,
    top_pt: Vec<u32>,
    bottom_v: Vec<u32>,
    top_v: Vec<u32>,
}

struct StepDoc {
    lines: Vec<String>,
    next: u32,
}

/// Contract: crates/io/src/step_merge.rs
impl step_merge::StepWriter for StepDoc {
    fn next_id(&self) -> u32 {
        self.next
    }
    fn add(&mut self, body: &str) -> Result<u32, String> {
        StepDoc::add(self, body)
    }
    fn push_entity(&mut self, id: u32, body: &str) -> Result<(), String> {
        if id > STEP_MAX_ENTITIES {
            return Err("the board is too complex for one STEP file".to_string());
        }
        let line = format!("#{id} = {body};");
        if id < self.next {
            self.lines[id as usize - 1] = line;
            return Ok(());
        }
        if id != self.next {
            return Err("the merged model has an unexpected entity id".into());
        }
        self.lines.push(line);
        self.next = id + 1;
        Ok(())
    }
    fn entity_body(&self, id: u32) -> Option<String> {
        let line = self.lines.get(id as usize - 1)?;
        let body = line.split_once('=')?.1.trim();
        Some(body.trim_end_matches(';').to_string())
    }
    fn set_entity(&mut self, id: u32, body: &str) -> Result<(), String> {
        if id == 0 || id as usize > self.lines.len() {
            return Err("entity id is out of range".into());
        }
        self.set(id, body);
        Ok(())
    }
    fn point(&mut self, c: (f64, f64, f64)) -> Result<u32, String> {
        StepDoc::point(self, c)
    }
    fn direction(&mut self, d: (f64, f64, f64)) -> Result<u32, String> {
        StepDoc::direction(self, d)
    }
}

impl StepDoc {
    fn new() -> Self {
        StepDoc {
            lines: Vec::new(),
            next: 1,
        }
    }
    fn add(&mut self, body: &str) -> Result<u32, String> {
        if self.next > STEP_MAX_ENTITIES {
            return Err("the board is too complex for one STEP file".to_string());
        }
        let id = self.next;
        self.next += 1;
        self.lines.push(format!("#{id} = {body};"));
        Ok(id)
    }
    fn set(&mut self, id: u32, body: &str) {
        self.lines[id as usize - 1] = format!("#{id} = {body};");
    }
    fn n(v: f64) -> String {
        format!("{:.4}", v + 0.0)
    }
    fn point(&mut self, c: Coords) -> Result<u32, String> {
        self.add(&format!(
            "CARTESIAN_POINT('',({},{},{}))",
            Self::n(c.0),
            Self::n(c.1),
            Self::n(c.2)
        ))
    }
    /// A cartesian point carrying a name, for datum labels.
    fn named_point(&mut self, name: &str, c: Coords) -> Result<u32, String> {
        self.add(&format!(
            "CARTESIAN_POINT('{}',({},{},{}))",
            name.replace('\'', "''"),
            Self::n(c.0),
            Self::n(c.1),
            Self::n(c.2)
        ))
    }
    fn direction(&mut self, d: Coords) -> Result<u32, String> {
        self.add(&format!(
            "DIRECTION('',({},{},{}))",
            Self::n(d.0),
            Self::n(d.1),
            Self::n(d.2)
        ))
    }
    fn vector(&mut self, dir: u32, length: f64) -> Result<u32, String> {
        self.add(&format!(
            "VECTOR('',#{dir},{})",
            Self::n(length.max(0.0001))
        ))
    }
    fn oriented_edge(&mut self, edge: u32, forward: bool) -> Result<u32, String> {
        let sense = if forward { ".T." } else { ".F." };
        self.add(&format!("ORIENTED_EDGE('',*,*,#{edge},{sense})"))
    }
    fn edge_curve_between(
        &mut self,
        v_start: u32,
        v_end: u32,
        point_start: u32,
        from: Coords,
        to: Coords,
    ) -> Result<u32, String> {
        let delta = (to.0 - from.0, to.1 - from.1, to.2 - from.2);
        let length = (delta.0 * delta.0 + delta.1 * delta.1 + delta.2 * delta.2).sqrt();
        if length < 1e-12 {
            return Err("degenerate edge in a STEP solid".into());
        }
        let dir = self.direction(delta)?;
        let vec = self.vector(dir, length)?;
        let line = self.add(&format!("LINE('',#{point_start},#{vec})"))?;
        self.add(&format!("EDGE_CURVE('',#{v_start},#{v_end},#{line},.T.)"))
    }
    /// Add one oriented edge, sharing geometry with the opposite face when possible.
    fn shared_oriented_edge(
        &mut self,
        share: &mut PrismEdgeShare<'_>,
        segment: PrismEdgeSegment,
    ) -> Result<u32, String> {
        let PrismEdgeSegment {
            v_from,
            v_to,
            p_from,
            p_to,
            c_from,
            c_to,
        } = segment;
        let key = if v_from < v_to {
            (v_from, v_to)
        } else {
            (v_to, v_from)
        };
        let edge = if let Some(&id) = share.cache.get(&key) {
            id
        } else {
            let (v_lo, v_hi, p_lo, c_lo, c_hi) = if v_from < v_to {
                (v_from, v_to, p_from, c_from, c_to)
            } else {
                (v_to, v_from, p_to, c_to, c_from)
            };
            let id = self.edge_curve_between(v_lo, v_hi, p_lo, c_lo, c_hi)?;
            share.cache.insert(key, id);
            id
        };
        let forward = v_from == key.0 && v_to == key.1;
        let oriented = self.oriented_edge(edge, forward)?;
        *share.use_count.entry(edge).or_insert(0) += if forward { 1 } else { -1 };
        Ok(oriented)
    }
    fn advanced_face_from_loop(
        &mut self,
        oriented: &[u32],
        plane_origin: u32,
        normal: Coords,
        reference: Coords,
    ) -> Result<u32, String> {
        let listed: Vec<String> = oriented.iter().map(|e| format!("#{e}")).collect();
        let loop_id = self.add(&format!("EDGE_LOOP('',({}))", listed.join(",")))?;
        let bound = self.add(&format!("FACE_OUTER_BOUND('',#{loop_id},.T.)"))?;
        let axis = self.direction(normal)?;
        let ref_dir = self.direction(reference)?;
        let placement = self.add(&format!(
            "AXIS2_PLACEMENT_3D('',#{plane_origin},#{axis},#{ref_dir})"
        ))?;
        let plane = self.add(&format!("PLANE('',#{placement})"))?;
        self.add(&format!("ADVANCED_FACE('',(#{bound}),#{plane},.T.)"))
    }
    /// Extrude a closed polygon from z=0 to z=depth, returning the advanced
    /// face ids that close the prism.
    fn prism(&mut self, ring: &[Point], depth: f64, thin: bool) -> Result<Vec<u32>, String> {
        self.prism_between(ring, 0.0, depth, thin)
    }
    /// Extrude a closed polygon from z0 to z1 with shared edges between faces.
    fn prism_between(
        &mut self,
        ring: &[Point],
        z0: f64,
        z1: f64,
        thin: bool,
    ) -> Result<Vec<u32>, String> {
        let mut ring = if thin {
            thin_ring(ring)
        } else {
            prepare_ring(ring)
        };
        if ring_signed_area(&ring) < 0.0 {
            ring.reverse();
        }
        let count = ring.len();
        if count < 3 {
            return Ok(Vec::new());
        }
        let mut bottom_pt = Vec::with_capacity(count);
        let mut top_pt = Vec::with_capacity(count);
        let mut bottom_v = Vec::with_capacity(count);
        let mut top_v = Vec::with_capacity(count);
        for p in &ring {
            let b = (p.x, p.y, z0);
            let t = (p.x, p.y, z1);
            let bp = self.point(b)?;
            let tp = self.point(t)?;
            bottom_pt.push(bp);
            top_pt.push(tp);
            bottom_v.push(self.add(&format!("VERTEX_POINT('',#{bp})"))?);
            top_v.push(self.add(&format!("VERTEX_POINT('',#{tp})"))?);
        }
        let mut edge_cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut edge_use: HashMap<u32, i32> = HashMap::new();
        let mut share = PrismEdgeShare {
            cache: &mut edge_cache,
            use_count: &mut edge_use,
        };
        let mut faces = Vec::new();
        for index in 0..count {
            let next = (index + 1) % count;
            let a = ring[index];
            let b = ring[next];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let length = (dx * dx + dy * dy).sqrt();
            if length < 1e-9 {
                continue;
            }
            let ux = dx / length;
            let uy = dy / length;
            let (nx, ny) = (uy, -ux);
            let bi = bottom_v[index];
            let bj = bottom_v[next];
            let ti = top_v[index];
            let tj = top_v[next];
            let c_bi = (a.x, a.y, z0);
            let c_bj = (b.x, b.y, z0);
            let c_ti = (a.x, a.y, z1);
            let c_tj = (b.x, b.y, z1);
            let oriented = [
                self.shared_oriented_edge(
                    &mut share,
                    PrismEdgeSegment {
                        v_from: bi,
                        v_to: bj,
                        p_from: bottom_pt[index],
                        p_to: bottom_pt[next],
                        c_from: c_bi,
                        c_to: c_bj,
                    },
                )?,
                self.shared_oriented_edge(
                    &mut share,
                    PrismEdgeSegment {
                        v_from: bj,
                        v_to: tj,
                        p_from: bottom_pt[next],
                        p_to: top_pt[next],
                        c_from: c_bj,
                        c_to: c_tj,
                    },
                )?,
                self.shared_oriented_edge(
                    &mut share,
                    PrismEdgeSegment {
                        v_from: tj,
                        v_to: ti,
                        p_from: top_pt[next],
                        p_to: top_pt[index],
                        c_from: c_tj,
                        c_to: c_ti,
                    },
                )?,
                self.shared_oriented_edge(
                    &mut share,
                    PrismEdgeSegment {
                        v_from: ti,
                        v_to: bi,
                        p_from: top_pt[index],
                        p_to: bottom_pt[index],
                        c_from: c_ti,
                        c_to: c_bi,
                    },
                )?,
            ];
            faces.push(self.advanced_face_from_loop(
                &oriented,
                bottom_pt[index],
                (nx, ny, 0.0),
                (ux, uy, 0.0),
            )?);
        }
        let bottom_first = count - 1;
        let mut bottom_oriented = Vec::with_capacity(count);
        for i in (0..count).rev() {
            let j = if i == 0 { count - 1 } else { i - 1 };
            let c_i = (ring[i].x, ring[i].y, z0);
            let c_j = (ring[j].x, ring[j].y, z0);
            bottom_oriented.push(self.shared_oriented_edge(
                &mut share,
                PrismEdgeSegment {
                    v_from: bottom_v[i],
                    v_to: bottom_v[j],
                    p_from: bottom_pt[i],
                    p_to: bottom_pt[j],
                    c_from: c_i,
                    c_to: c_j,
                },
            )?);
        }
        faces.push(self.advanced_face_from_loop(
            &bottom_oriented,
            bottom_pt[bottom_first],
            (0.0, 0.0, -1.0),
            (1.0, 0.0, 0.0),
        )?);
        let mut top_oriented = Vec::with_capacity(count);
        for i in 0..count {
            let j = (i + 1) % count;
            let c_i = (ring[i].x, ring[i].y, z1);
            let c_j = (ring[j].x, ring[j].y, z1);
            top_oriented.push(self.shared_oriented_edge(
                &mut share,
                PrismEdgeSegment {
                    v_from: top_v[i],
                    v_to: top_v[j],
                    p_from: top_pt[i],
                    p_to: top_pt[j],
                    c_from: c_i,
                    c_to: c_j,
                },
            )?);
        }
        faces.push(self.advanced_face_from_loop(
            &top_oriented,
            top_pt[0],
            (0.0, 0.0, 1.0),
            (1.0, 0.0, 0.0),
        )?);
        for use_count in edge_use.values() {
            if *use_count != 0 {
                return Err("a STEP solid edge is not shared by two faces".into());
            }
        }
        Ok(faces)
    }

    fn build_ring_geom(&mut self, ring: &[Point], z0: f64, z1: f64) -> Result<RingGeom, String> {
        let count = ring.len();
        let mut bottom_pt = Vec::with_capacity(count);
        let mut top_pt = Vec::with_capacity(count);
        let mut bottom_v = Vec::with_capacity(count);
        let mut top_v = Vec::with_capacity(count);
        for p in ring {
            let b = (p.x, p.y, z0);
            let t = (p.x, p.y, z1);
            let bp = self.point(b)?;
            let tp = self.point(t)?;
            bottom_pt.push(bp);
            top_pt.push(tp);
            bottom_v.push(self.add(&format!("VERTEX_POINT('',#{bp})"))?);
            top_v.push(self.add(&format!("VERTEX_POINT('',#{tp})"))?);
        }
        Ok(RingGeom {
            ring: ring.to_vec(),
            z0,
            z1,
            bottom_pt,
            top_pt,
            bottom_v,
            top_v,
        })
    }

    fn prism_side_walls(
        &mut self,
        share: &mut PrismEdgeShare<'_>,
        geom: &RingGeom,
    ) -> Result<Vec<u32>, String> {
        let count = geom.ring.len();
        let z0 = geom.z0;
        let z1 = geom.z1;
        let mut faces = Vec::new();
        for index in 0..count {
            let next = (index + 1) % count;
            let a = geom.ring[index];
            let b = geom.ring[next];
            let dx = b.x - a.x;
            let dy = b.y - a.y;
            let length = (dx * dx + dy * dy).sqrt();
            if length < 1e-9 {
                continue;
            }
            let ux = dx / length;
            let uy = dy / length;
            let (nx, ny) = (uy, -ux);
            let bi = geom.bottom_v[index];
            let bj = geom.bottom_v[next];
            let ti = geom.top_v[index];
            let tj = geom.top_v[next];
            let c_bi = (a.x, a.y, z0);
            let c_bj = (b.x, b.y, z0);
            let c_ti = (a.x, a.y, z1);
            let c_tj = (b.x, b.y, z1);
            let oriented = [
                self.shared_oriented_edge(
                    share,
                    PrismEdgeSegment {
                        v_from: bi,
                        v_to: bj,
                        p_from: geom.bottom_pt[index],
                        p_to: geom.bottom_pt[next],
                        c_from: c_bi,
                        c_to: c_bj,
                    },
                )?,
                self.shared_oriented_edge(
                    share,
                    PrismEdgeSegment {
                        v_from: bj,
                        v_to: tj,
                        p_from: geom.bottom_pt[next],
                        p_to: geom.top_pt[next],
                        c_from: c_bj,
                        c_to: c_tj,
                    },
                )?,
                self.shared_oriented_edge(
                    share,
                    PrismEdgeSegment {
                        v_from: tj,
                        v_to: ti,
                        p_from: geom.top_pt[next],
                        p_to: geom.top_pt[index],
                        c_from: c_tj,
                        c_to: c_ti,
                    },
                )?,
                self.shared_oriented_edge(
                    share,
                    PrismEdgeSegment {
                        v_from: ti,
                        v_to: bi,
                        p_from: geom.top_pt[index],
                        p_to: geom.bottom_pt[index],
                        c_from: c_ti,
                        c_to: c_bi,
                    },
                )?,
            ];
            faces.push(self.advanced_face_from_loop(
                &oriented,
                geom.bottom_pt[index],
                (nx, ny, 0.0),
                (ux, uy, 0.0),
            )?);
        }
        Ok(faces)
    }

    fn cap_oriented_loop(
        &mut self,
        share: &mut PrismEdgeShare<'_>,
        geom: &RingGeom,
        top: bool,
        forward: bool,
    ) -> Result<Vec<u32>, String> {
        let count = geom.ring.len();
        let z = if top { geom.z1 } else { geom.z0 };
        let (vertices, points) = if top {
            (&geom.top_v, &geom.top_pt)
        } else {
            (&geom.bottom_v, &geom.bottom_pt)
        };
        let mut oriented = Vec::with_capacity(count);
        for i in 0..count {
            let j = if forward {
                (i + 1) % count
            } else {
                (i + count - 1) % count
            };
            let c_i = (geom.ring[i].x, geom.ring[i].y, z);
            let c_j = (geom.ring[j].x, geom.ring[j].y, z);
            oriented.push(self.shared_oriented_edge(
                share,
                PrismEdgeSegment {
                    v_from: vertices[i],
                    v_to: vertices[j],
                    p_from: points[i],
                    p_to: points[j],
                    c_from: c_i,
                    c_to: c_j,
                },
            )?);
        }
        Ok(oriented)
    }

    fn advanced_face_with_holes(
        &mut self,
        outer_oriented: &[u32],
        inner_oriented: &[Vec<u32>],
        plane_origin: u32,
        normal: Coords,
        reference: Coords,
    ) -> Result<u32, String> {
        let listed_outer: Vec<String> = outer_oriented.iter().map(|e| format!("#{e}")).collect();
        let loop_id = self.add(&format!("EDGE_LOOP('',({}))", listed_outer.join(",")))?;
        let outer_bound = self.add(&format!("FACE_OUTER_BOUND('',#{loop_id},.T.)"))?;
        let mut bounds = vec![outer_bound];
        for inner in inner_oriented {
            let listed: Vec<String> = inner.iter().map(|e| format!("#{e}")).collect();
            let hole_loop = self.add(&format!("EDGE_LOOP('',({}))", listed.join(",")))?;
            bounds.push(self.add(&format!("FACE_INNER_BOUND('',#{hole_loop},.T.)"))?);
        }
        let listed_bounds: Vec<String> = bounds.iter().map(|b| format!("#{b}")).collect();
        let axis = self.direction(normal)?;
        let ref_dir = self.direction(reference)?;
        let placement = self.add(&format!(
            "AXIS2_PLACEMENT_3D('',#{plane_origin},#{axis},#{ref_dir})"
        ))?;
        let plane = self.add(&format!("PLANE('',#{placement})"))?;
        self.add(&format!(
            "ADVANCED_FACE('',({}),#{plane},.T.)",
            listed_bounds.join(",")
        ))
    }

    /// Extrude a counter-clockwise outer ring with clockwise holes from z0 to z1.
    fn prism_with_holes(
        &mut self,
        outer: &[Point],
        holes: &[Vec<Point>],
        z0: f64,
        z1: f64,
    ) -> Result<Vec<u32>, String> {
        let mut outer = prepare_ring(outer);
        if ring_signed_area(&outer) < 0.0 {
            outer.reverse();
        }
        let hole_rings: Vec<Vec<Point>> = holes
            .iter()
            .map(|hole| {
                let mut ring = prepare_ring(hole);
                if ring_signed_area(&ring) > 0.0 {
                    ring.reverse();
                }
                ring
            })
            .filter(|ring| ring.len() >= 3)
            .collect();
        if outer.len() < 3 {
            return Ok(Vec::new());
        }
        let mut edge_cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut edge_use: HashMap<u32, i32> = HashMap::new();
        let mut share = PrismEdgeShare {
            cache: &mut edge_cache,
            use_count: &mut edge_use,
        };
        let mut faces = Vec::new();
        let outer_geom = self.build_ring_geom(&outer, z0, z1)?;
        faces.extend(self.prism_side_walls(&mut share, &outer_geom)?);
        let mut hole_geoms = Vec::with_capacity(hole_rings.len());
        for ring in &hole_rings {
            let geom = self.build_ring_geom(ring, z0, z1)?;
            faces.extend(self.prism_side_walls(&mut share, &geom)?);
            hole_geoms.push(geom);
        }
        let top_outer = self.cap_oriented_loop(&mut share, &outer_geom, true, true)?;
        let top_inner: Vec<Vec<u32>> = hole_geoms
            .iter()
            .map(|geom| self.cap_oriented_loop(&mut share, geom, true, true))
            .collect::<Result<_, _>>()?;
        faces.push(self.advanced_face_with_holes(
            &top_outer,
            &top_inner,
            outer_geom.top_pt[0],
            (0.0, 0.0, 1.0),
            (1.0, 0.0, 0.0),
        )?);
        let bottom_outer = self.cap_oriented_loop(&mut share, &outer_geom, false, false)?;
        let bottom_inner: Vec<Vec<u32>> = hole_geoms
            .iter()
            .map(|geom| self.cap_oriented_loop(&mut share, geom, false, false))
            .collect::<Result<_, _>>()?;
        faces.push(self.advanced_face_with_holes(
            &bottom_outer,
            &bottom_inner,
            outer_geom.bottom_pt[outer_geom.bottom_pt.len() - 1],
            (0.0, 0.0, -1.0),
            (1.0, 0.0, 0.0),
        )?);
        for use_count in edge_use.values() {
            if *use_count != 0 {
                return Err("a STEP solid edge is not shared by two faces".into());
            }
        }
        Ok(faces)
    }
}

fn ring_signed_area(ring: &[Point]) -> f64 {
    let mut sum = 0.0;
    for index in 0..ring.len() {
        let next = (index + 1) % ring.len();
        sum += ring[index].x * ring[next].y - ring[next].x * ring[index].y;
    }
    sum * 0.5
}

/// Drop the duplicated closing vertex and consecutive duplicates from a ring.
fn prepare_ring(points: &[Point]) -> Vec<Point> {
    let mut ring: Vec<Point> = points.to_vec();
    if let (Some(first), Some(last)) = (ring.first().copied(), ring.last().copied())
        && ring.len() > 1
        && (first.x - last.x).abs() < 1e-9
        && (first.y - last.y).abs() < 1e-9
    {
        ring.pop();
    }
    let mut deduped: Vec<Point> = Vec::with_capacity(ring.len());
    for point in ring {
        if let Some(last) = deduped.last()
            && (point.x - last.x).abs() < 1e-9
            && (point.y - last.y).abs() < 1e-9
        {
            continue;
        }
        deduped.push(point);
    }
    if deduped.len() > 1
        && let (Some(first), Some(last)) = (deduped.first().copied(), deduped.last().copied())
        && (first.x - last.x).abs() < 1e-9
        && (first.y - last.y).abs() < 1e-9
    {
        deduped.pop();
    }
    deduped
}

/// Thin long pad rings so rounded pads stay affordable.
fn thin_ring(points: &[Point]) -> Vec<Point> {
    let mut ring = prepare_ring(points);
    while ring.len() > STEP_MAX_RING {
        ring = ring.into_iter().step_by(2).collect();
    }
    ring
}

/// Halve a dense board outline until its prism fits the STEP entity budget.
fn thin_board_outline_for_step(points: &[Point]) -> Vec<Point> {
    let mut ring = prepare_ring(points);
    let budget = STEP_MAX_ENTITIES.saturating_sub(STEP_BOARD_NON_OUTLINE_ENTITY_BUDGET);
    while ring.len() > 3 {
        let prism_entities = 16 + STEP_BOARD_PRISM_ENTITIES_PER_VERTEX * ring.len() as u32;
        if prism_entities <= budget && ring.len() <= STEP_BOARD_MAX_OUTLINE_VERTICES {
            break;
        }
        ring = ring.into_iter().step_by(2).collect();
    }
    ring
}

/// Result of a STEP export that may include vendor model bodies.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StepExport {
    pub text: String,
    pub notes: Vec<String>,
}

/// Resolve model paths from embedded project files and, on native builds, a
/// project folder passed by the export caller.
pub fn project_step_loader<'a>(
    project: &'a Project,
    base: Option<&'a Path>,
) -> impl Fn(&str) -> Option<Vec<u8>> + 'a {
    move |path| {
        if path.is_empty() {
            return None;
        }
        let name = Path::new(path)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or(path);
        for file in &project.files {
            if file.name == path
                || file.name == name
                || file.name.ends_with(&format!("/{name}"))
                || file.name.ends_with(&format!("\\{name}"))
            {
                return Some(file.data.as_bytes().to_vec());
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(base) = base {
            let direct = base.join(path);
            if direct.is_file() {
                return std::fs::read(direct).ok();
            }
            let leaf = base.join(name);
            if leaf.is_file() {
                return std::fs::read(leaf).ok();
            }
        }
        None
    }
}

fn step_path_is_exchange(path: &str) -> bool {
    matches!(
        Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("step") | Some("stp")
    )
}

/// Export the board as an AP214 STEP file: one solid for the board outline,
/// one solid per placed pad prism, plus one box solid per placed part, in
/// millimetres.
pub fn step_board(p: &Project) -> Result<String, String> {
    Ok(step_board_with_models(p, &|_| None)?.text)
}

/// Like [`step_board`], but replaces each part box with a vendor STEP body
/// when `loader` returns readable exchange text for the footprint model path.
pub fn step_board_with_models(
    p: &Project,
    loader: &dyn Fn(&str) -> Option<Vec<u8>>,
) -> Result<StepExport, String> {
    let mut for_validate = p.clone();
    if let Some(outline) = for_validate.board.outline.as_mut() {
        *outline = thin_board_outline_for_step(outline);
    }
    for_validate.validate()?;
    let depth = p.board.thickness;
    let outline: Vec<Point> = match &p.board.outline {
        Some(o) if o.len() >= 3 => thin_board_outline_for_step(o),
        _ => vec![
            Point::new(0.0, 0.0),
            Point::new(p.board.width, 0.0),
            Point::new(p.board.width, p.board.height),
            Point::new(0.0, p.board.height),
        ],
    };
    let mut doc = StepDoc::new();
    doc.add("PRODUCT('BOARD','pcbcraft board','',('Mechanical Design'))")?;
    doc.add("PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#1,.NOT_KNOWN.)")?;
    doc.add("PRODUCT_CONTEXT('',#1,'mechanical')")?;
    let board_product_definition = doc.add("PRODUCT_DEFINITION('design','',#2,#3)")?;
    doc.add("PRODUCT_DEFINITION_SHAPE('','',#4)")?;
    let shape = doc.add("SHAPE_REPRESENTATION('board',(#14,#15),#7)")?;
    doc.add("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#11))GLOBAL_UNIT_ASSIGNED_CONTEXT((#8,#9,#10))REPRESENTATION_CONTEXT('','',''))")?;
    doc.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.)LENGTH_MEASURE())")?;
    doc.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")?;
    doc.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_MEASURE())")?;
    doc.add("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.001),#8,'distance_accuracy_value','confusion accuracy')")?;
    let origin = doc.point((0.0, 0.0, 0.0))?;
    let axis = doc.direction((0.0, 0.0, 1.0))?;
    let reference = doc.direction((1.0, 0.0, 0.0))?;
    let base = doc.add(&format!(
        "AXIS2_PLACEMENT_3D('',#{origin},#{axis},#{reference})"
    ))?;
    doc.add("SHAPE_DEFINITION_REPRESENTATION(#5,#6)")?;
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mut items = vec![base];
    let surfaces = board_mesh::step_board_surfaces_for_solid(&outline, &p.board.cutouts)?;
    // A cutout can split the board. Each piece is its own closed shell, so it is its own solid.
    for (piece_outer, piece_holes) in surfaces {
        let faces = if piece_holes.is_empty() {
            doc.prism(&piece_outer, depth, false)?
        } else {
            doc.prism_with_holes(&piece_outer, &piece_holes, 0.0, depth)?
        };
        if faces.is_empty() {
            continue;
        }
        let listed: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = doc.add(&format!("CLOSED_SHELL('',({}))", listed.join(",")))?;
        items.push(doc.add(&format!("MANIFOLD_SOLID_BREP('BOARD',#{shell})"))?);
    }
    for footprint in &p.board.footprints {
        let part_name = refs
            .get(&footprint.component)
            .map(|c| c.reference.as_str())
            .unwrap_or("?");
        for pad in &footprint.pads {
            let ring: Vec<Point> = pad
                .outline_points()
                .into_iter()
                .map(|pos| footprint.place(pos))
                .collect();
            let faces = doc.prism(&ring, depth, true)?;
            if faces.is_empty() {
                continue;
            }
            let listed: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
            let shell = doc.add(&format!("CLOSED_SHELL('',({}))", listed.join(",")))?;
            let label = format!(
                "PAD_{}_{}",
                part_name.replace('\'', "''"),
                pad.number.replace('\'', "''")
            );
            items.push(doc.add(&format!("MANIFOLD_SOLID_BREP('{label}',#{shell})"))?);
        }
    }
    let mut notes = Vec::new();
    for body in part_bodies::part_boxes(p) {
        let mut placed_vendor = false;
        if let Some(fp) = p.board.footprints.iter().find(|f| {
            refs.get(&f.component)
                .is_some_and(|c| c.reference == body.name)
        }) && let Some(model) = refs
            .get(&fp.component)
            .and_then(|c| c.library_footprint.as_ref())
            .and_then(|l| l.definition.model.as_ref())
            .filter(|m| step_path_is_exchange(&m.path))
        {
            if let Some(bytes) = loader(&model.path) {
                if bytes.len() > step_merge::MAX_EXCHANGE_BYTES {
                    notes.push(format!(
                        "{}: the model file is over the size limit for a board export",
                        body.name
                    ));
                } else {
                    let text = String::from_utf8_lossy(&bytes).into_owned();
                    match step_merge::parse_exchange(&text) {
                        Ok(exchange) => {
                            let matrix = model_matrix(
                                model,
                                fp.position,
                                fp.rotation,
                                part_bodies::is_bottom_side(fp),
                                depth,
                            );
                            match step_merge::append_body(&mut doc, exchange, &body.name) {
                                Ok(links) => {
                                    let board_assembly = step_merge::BoardAssemblyContext {
                                        product_definition: board_product_definition,
                                        shape_representation: shape,
                                        axis,
                                        reference,
                                    };
                                    match step_merge::write_occurrence(
                                        &mut doc,
                                        &board_assembly,
                                        &links,
                                        &matrix,
                                        &body.name,
                                    ) {
                                        Ok(board_placement) => {
                                            items.push(board_placement);
                                            placed_vendor = true;
                                        }
                                        Err(_) => {
                                            notes.push(format!(
                                                "{}: the model could not be placed on the board",
                                                body.name
                                            ));
                                        }
                                    }
                                }
                                Err(reason) => {
                                    notes.push(format!("{}: {reason}", body.name));
                                }
                            }
                        }
                        Err(reason) => notes.push(format!("{}: {reason}", body.name)),
                    }
                }
            } else {
                notes.push(format!(
                    "{}: no model file was found at {}",
                    body.name, model.path
                ));
            }
        }
        if placed_vendor {
            continue;
        }
        let faces = doc.prism_between(&body.ring, body.z0, body.z1, true)?;
        if faces.is_empty() {
            continue;
        }
        let listed: Vec<String> = faces.iter().map(|f| format!("#{f}")).collect();
        let shell = doc.add(&format!("CLOSED_SHELL('',({}))", listed.join(",")))?;
        let name = body.name.replace('\'', "''");
        items.push(doc.add(&format!("MANIFOLD_SOLID_BREP('{name}',#{shell})"))?);
    }
    for datum in &p.board.datums {
        let at = p.datum_position(datum);
        let label = format!("DATUM_{}", datum.name);
        let point = doc.named_point(&label, (at.x, at.y, 0.0))?;
        let placement = doc.add(&format!(
            "AXIS2_PLACEMENT_3D('{}',#{point},#{axis},#{reference})",
            label.replace('\'', "''")
        ))?;
        items.push(point);
        items.push(placement);
    }
    let listed: Vec<String> = items.iter().map(|i| format!("#{i}")).collect();
    doc.set(
        shape,
        &format!("SHAPE_REPRESENTATION('board',({}),#7)", listed.join(",")),
    );
    let mut out = String::new();
    out.push_str("ISO-10303-21;\nHEADER;\n");
    out.push_str("FILE_DESCRIPTION(('pcbcraft board export'),'2;1');\n");
    out.push_str("FILE_NAME('board.step','','','(pcbcraft)','pcbcraft','pcbcraft','');\n");
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
    out.push_str("ENDSEC;\nDATA;\n");
    for line in &doc.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(StepExport { text: out, notes })
}
/// Board as a VRML 2.0 scene for mechanical viewers: one solid prism for the
/// board outline (the rectangle when no free-form outline is recorded) and one
/// prism per placed pad, each an indexed face set with a bottom cap, four side
/// faces per ring segment and a top cap.
pub fn vrml_board(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_PRISMS: usize = 20_000;
    const MAX_FACES: usize = 200_000;
    let depth = p.board.thickness;
    let outline: Vec<Point> = match &p.board.outline {
        Some(o) if o.len() >= 3 => o.clone(),
        _ => vec![
            Point::new(0.0, 0.0),
            Point::new(p.board.width, 0.0),
            Point::new(p.board.width, p.board.height),
            Point::new(0.0, p.board.height),
        ],
    };
    let mut rings = vec![(outline, 0.0, depth)];
    for footprint in &p.board.footprints {
        for pad in &footprint.pads {
            rings.push((
                pad.outline_points()
                    .into_iter()
                    .map(|pos| footprint.place(pos))
                    .collect(),
                0.0,
                depth,
            ));
        }
    }
    for body in part_bodies::part_boxes(p) {
        rings.push((body.ring, body.z0, body.z1));
    }
    if rings.len() > MAX_PRISMS {
        return Err("mechanical scene exceeds the solid limit".into());
    }
    let mut out = String::new();
    out.push_str("#VRML V2.0 utf8\n# pcbcraft board\n");
    let mut faces = 0usize;
    for (ring, z0, z1) in &rings {
        let base = 0usize;
        let ring = thin_ring(ring);
        let (z0, z1) = (*z0, *z1);
        let count = ring.len();
        if count < 3 {
            continue;
        }
        faces += 4 * count;
        if faces > MAX_FACES {
            return Err("mechanical scene exceeds the face limit".into());
        }
        let mut coords = String::new();
        for index in 0..count {
            let next = (index + 1) % count;
            let a = ring[index];
            let b = ring[next];
            coords.push_str(&format!(
                "{} {} {},{} {} {},{} {} {},{} {} {},",
                f64s(a.x),
                f64s(a.y),
                f64s(z0),
                f64s(b.x),
                f64s(b.y),
                f64s(z0),
                f64s(b.x),
                f64s(b.y),
                f64s(z1),
                f64s(a.x),
                f64s(a.y),
                f64s(z1),
            ));
        }

        let mut idx = Vec::new();
        for quad in 0..count {
            let q = base + quad * 4;
            idx.push(format!("{} {} {} {} -1", q, q + 1, q + 2, q + 3));
        }
        let cap: Vec<usize> = (0..count).map(|index| base + index * 4).collect();
        idx.push(format!(
            "{} -1",
            cap.iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        ));
        let topcap: Vec<usize> = (0..count).rev().map(|index| base + index * 4 + 2).collect();
        idx.push(format!(
            "{} -1",
            topcap
                .iter()
                .map(|i| i.to_string())
                .collect::<Vec<_>>()
                .join(" ")
        ));
        out.push_str(&format!(
            "Shape {{\n  appearance Appearance {{ material Material {{ diffuseColor 0.13 0.55 0.13 }} }}\n  geometry IndexedFaceSet {{\n    coord Coordinate {{ point [\n      {}\n    ] }}\n    coordIndex [\n      {}\n    ] solid\n  }}\n}}\n",
            coords,
            idx.join("\n      "),
        ));
    }
    if out.matches("IndexedFaceSet").count() == 0 {
        return Err("board has no solids to export".into());
    }
    Ok(out)
}
fn f64s(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if r == 0.0 { "0".into() } else { format!("{r}") }
}

/// Layer rows for the note layers the placed footprints draw on. A board that uses none
/// lists none.
fn kicad_note_layers(p: &Project) -> String {
    let used: BTreeSet<&str> = p
        .board
        .footprints
        .iter()
        .filter_map(|f| p.component(f.component)?.library_footprint.as_ref())
        .flat_map(|l| l.definition.graphics.iter())
        .map(board_import::graphic_layer)
        .collect();
    [
        (40, "Dwgs.User"),
        (41, "Cmts.User"),
        (42, "Eco1.User"),
        (43, "Eco2.User"),
    ]
    .iter()
    .filter(|(_, name)| used.contains(name))
    .map(|(row, name)| format!(" ({row} \"{name}\" user)"))
    .collect()
}

/// Export the board as a KiCad PCB file, with nets, pads, tracks, vias,
/// silkscreen, solder mask, paste, and courtyard geometry.
pub fn kicad_board(p: &Project) -> Result<String, String> {
    p.validate()?;
    let b = &p.board;
    // Board files are y down; footprint-local geometry is already in that space.
    let down = |point: Point| Point::new(point.x, b.height - point.y);
    let mut s = format!(
        "(kicad_pcb (version 20240108) (generator \"pcbcraft\")\n (general (thickness {})){}\n (layers{} (34 \"B.Paste\" user) (35 \"F.Paste\" user) (36 \"B.SilkS\" user \"b.silkscreen\") (37 \"F.SilkS\" user \"f.silkscreen\") (38 \"B.Mask\" user) (39 \"F.Mask\" user){} (44 \"Edge.Cuts\" user) (46 \"B.CrtYd\" user) (47 \"F.CrtYd\" user) (48 \"B.Fab\" user) (49 \"F.Fab\" user))\n (setup{} (pad_to_mask_clearance 0))\n (net 0 \"\")\n",
        f64s(b.thickness),
        // A page size kept from the source file is written back by the
        // preserved nodes below; only a fresh board gets the default.
        if has_preserved_node(&b.preserved, "(paper") {
            ""
        } else {
            " (paper \"A4\")"
        },
        kicad_copper_layers(p),
        kicad_note_layers(p),
        kicad_stackup(p)
    );
    write_preserved(&mut s, &b.preserved);
    for (i, n) in p.nets.iter().enumerate() {
        s.push_str(&format!(" (net {} {})\n", i + 1, quote(&n.name)));
    }
    let ordinal = |net: Option<u64>| {
        p.nets
            .iter()
            .position(|n| Some(n.id) == net)
            .map(|i| i + 1)
            .unwrap_or(0)
    };
    for f in &b.footprints {
        let Some(c) = p.component(f.component) else {
            return Err("missing component".into());
        };
        let name = c
            .library_footprint
            .as_ref()
            .map(|l| {
                if l.library == "project" {
                    format!("pcbcraft_{}", l.definition.name)
                } else {
                    format!("{}:{}", l.library, l.definition.name)
                }
            })
            .unwrap_or_else(|| format!("pcbcraft_{}", c.kind));
        let attr = if f.pads.iter().any(|p| {
            p.geometry
                .as_ref()
                .is_some_and(|g| g.pad_type == "thru_hole")
        }) {
            "through_hole"
        } else {
            "smd"
        };
        let (min, max) = footprint_bounds(p, f);
        let label_x = (min.x + max.x) / 2.0;
        let reference_y = min.y - 1.2;
        let value_y = max.y + 1.2;
        s.push_str(&format!(" (footprint {} (layer \"{}\") {} (at {} {} {})\n (property \"Reference\" {} (at {label_x} {reference_y} {}) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.15))))\n (property \"Value\" {} (at {label_x} {value_y} {}) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.15))))\n (attr {attr})\n",quote(&name),if f.board_side() == pcbcraft_doc::Layer::Back { "B.Cu" } else { "F.Cu" },uuid_node(&f.preserved, f.id, 1),f64s(f.position.x),f64s(down(f.position).y),f64s(f.rotation),quote(&c.reference),f64s(f.rotation),quote(&c.value),f64s(f.rotation)));
        if let Some(library) = &c.library_footprint {
            if let Some(m) = &library.definition.model {
                s.push_str(&format!(
                    " (model {} (offset (xyz {} {} {})) (scale (xyz {} {} {})) (rotate (xyz {} {} {})))\n",
                    quote(&m.path),
                    m.offset[0],
                    m.offset[1],
                    m.offset[2],
                    m.scale[0],
                    m.scale[1],
                    m.scale[2],
                    m.rotate[0],
                    m.rotate[1],
                    m.rotate[2]
                ));
            }
            if let Some(r) = &library.definition.rules {
                if let Some(v) = r.clearance {
                    s.push_str(&format!(" (clearance {v})\n"));
                }
                if let Some(v) = r.mask_margin {
                    s.push_str(&format!(" (solder_mask_margin {v})\n"));
                }
                if let Some(v) = r.paste_margin {
                    s.push_str(&format!(" (solder_paste_margin {v})\n"));
                }
                // A board file holds these corners in board space, not in footprint space.
                for area in &r.keepouts {
                    let outline: Vec<Point> =
                        f.keepout_outline(area).into_iter().map(down).collect();
                    let layers = f.keepout_layers(area, p.copper_layer_count());
                    s.push_str(&keepout_node(area, &layers, &outline));
                }
            }
            for graphic in &library.definition.graphics {
                let written = if f.board_side() == pcbcraft_doc::Layer::Back {
                    pcbcraft_doc::top_authored_graphic_from_bottom_board(graphic.clone())
                } else {
                    graphic.clone()
                };
                s.push_str(&kicad_graphic(&written, f.rotation)?);
            }
        } else {
            s.push_str(" (fp_rect (start -3.4 -1.4) (end 3.4 1.4) (stroke (width 0.12) (type solid)) (fill none) (layer \"F.SilkS\"))\n");
        }
        for (i, pad) in f.pads.iter().enumerate() {
            let net = pad.net.map(|n| p.net_name(n)).unwrap_or("");
            let (pad_type, shape, size, rotation, layers, ratio, drill) =
                if let Some(g) = &pad.geometry {
                    if !matches!(g.pad_type.as_str(), "smd" | "thru_hole" | "unplated")
                        || matches!(g.shape_kind(), pcbcraft_library::PadShape::Unsupported)
                        || (g.pad_type == "smd" && g.drill.is_some())
                        || ((g.pad_type == "thru_hole" || g.pad_type == "unplated")
                            && g.drill.is_none())
                    {
                        return Err(
                        "KiCad export supports standard SMD or plated through-hole pad geometry"
                            .into(),
                    );
                    }
                    (
                        if g.pad_type == "unplated" {
                            "np_thru_hole"
                        } else {
                            g.pad_type.as_str()
                        },
                        match g.shape_kind() {
                            pcbcraft_library::PadShape::Chamfered(_) => "roundrect",
                            _ => g.shape.as_str(),
                        },
                        g.size,
                        f.rotation + g.rotation,
                        f.pad_geometry_layers(pad)
                            .iter()
                            .map(|l| quote(l))
                            .collect::<Vec<_>>()
                            .join(" "),
                        kicad_pad_shape_detail(g),
                        g.drill
                            .as_ref()
                            .map(|d| {
                                let shape = if (d.size.x - d.size.y).abs() < 1e-9 {
                                    d.size.x.to_string()
                                } else {
                                    format!("oval {} {}", d.size.x, d.size.y)
                                };
                                format!(" (drill {shape} (offset {} {}))", d.offset.x, d.offset.y)
                            })
                            .unwrap_or_default(),
                    )
                } else {
                    (
                        "smd",
                        "circle",
                        Point::new(pad.diameter, pad.diameter),
                        f.rotation,
                        "\"F.Cu\" \"F.Mask\"".into(),
                        String::new(),
                        String::new(),
                    )
                };
            s.push_str(&format!(
                " (pad {} {pad_type} {shape} (at {} {} {}) (size {} {}) (layers {layers}){ratio}{drill} (net {} {}) (uuid {}))\n",
                quote(&pad.number),
                pad.offset.x,
                pad.offset.y,
                rotation,
                size.x,
                size.y,
                ordinal(pad.net),
                quote(net),
                uuid(f.id, i + 2),
            ));
        }
        write_preserved_inline(&mut s, &f.preserved);
        s.push_str(" )\n");
    }
    for t in &b.tracks {
        match t.arc {
            Some(mid) => {
                s.push_str(&format!(
                    " (arc (start {} {}) (mid {} {}) (end {} {}) (width {}) (layer {}) (net {}) {}",
                    t.start.x,
                    down(t.start).y,
                    mid.x,
                    down(mid).y,
                    t.end.x,
                    down(t.end).y,
                    t.width,
                    quote(&p.layer_name(t.layer)),
                    ordinal(Some(t.net)),
                    uuid_node(&t.preserved, t.id, 1)
                ));
                write_preserved_inline(&mut s, &t.preserved);
                s.push_str(")\n");
            }
            None => {
                s.push_str(&format!(
                    " (segment (start {} {}) (end {} {}) (width {}) (layer {}) (net {}) {}",
                    t.start.x,
                    down(t.start).y,
                    t.end.x,
                    down(t.end).y,
                    t.width,
                    quote(&p.layer_name(t.layer)),
                    ordinal(Some(t.net)),
                    uuid_node(&t.preserved, t.id, 1)
                ));
                write_preserved_inline(&mut s, &t.preserved);
                s.push_str(")\n");
            }
        }
    }
    for v in &b.vias {
        let (top, bottom) = p.via_span(v);
        s.push_str(&format!(
            " (via (at {} {}) (size {}) (drill {}) (layers {} {}) (net {}) {}",
            v.position.x,
            down(v.position).y,
            v.diameter,
            v.drill,
            quote(&p.layer_name(top)),
            quote(&p.layer_name(bottom)),
            ordinal(Some(v.net)),
            uuid_node(&v.preserved, v.id, 1)
        ));
        write_preserved_inline(&mut s, &v.preserved);
        s.push_str(")\n");
    }
    for z in &b.zones {
        s.push_str(&format!(
            " (zone (net {}) (net_name {}) (layer {}) {} (hatch edge 0.508){}{} (filled {})\n  (polygon (pts",
            ordinal(Some(z.net)),
            quote(p.net_name(z.net)),
            quote(&p.layer_name(z.layer)),
            uuid_node(&z.preserved, z.id, 1),
            // Defaults only when the source did not carry its own value.
            if has_preserved_node(&z.preserved, "(connect_pads") {
                ""
            } else {
                " (connect_pads (clearance 0.508))"
            },
            if has_preserved_node(&z.preserved, "(min_thickness") {
                ""
            } else {
                " (min_thickness 0.254)"
            },
            if z.filled { "yes" } else { "no" }
        ));
        for pt in z.outline.iter().take(z.outline.len().saturating_sub(1)) {
            s.push_str(&format!(" (xy {} {})", pt.x, down(*pt).y));
        }
        s.push_str("))\n");
        write_preserved_inline(&mut s, &z.preserved);
        s.push_str(" )\n");
    }
    for a in b.rule_areas.iter().filter(|a| a.keepout.is_some()) {
        let Some(k) = a.keepout else { continue };
        let allowed = |on: bool| if on { "not_allowed" } else { "allowed" };
        let layer = match a.layer {
            Some(l) => format!("(layer {})", quote(&p.layer_name(l))),
            None => "(layers \"F&B.Cu\")".to_string(),
        };
        let Some(corners) = p.rule_area_board_corners(a) else {
            continue;
        };
        let corners: Vec<String> = corners
            .into_iter()
            .rev()
            .map(|c| format!("(xy {} {})", c.x, down(c).y))
            .collect();
        s.push_str(&format!(
            " (zone (net 0) (net_name \"\") {layer} (uuid {}) (hatch edge 0.508) (keepout (tracks {}) (vias {}) (pads {}) (copperpour {}) (footprints allowed))\n  (polygon (pts {})))\n",
            quote(&uuid(a.id, 3)),
            allowed(k.tracks),
            allowed(k.vias),
            allowed(k.pads),
            allowed(k.zones),
            corners.join(" ")
        ));
    }
    match &b.outline {
        Some(o) => {
            s.push_str(" (gr_poly (pts");
            for pt in o {
                s.push_str(&format!(" (start {} {})", f64s(pt.x), f64s(down(*pt).y)));
            }
            s.push_str(
                ") (stroke (width 0.05) (type solid)) (fill none) (layer \"Edge.Cuts\"))\n",
            );
        }
        None => s.push_str(&format!(
            " (gr_rect (start 0 0) (end {} {}) (stroke (width 0.05) (type solid)) (fill none) (layer \"Edge.Cuts\"))\n",
            f64s(b.width),
            f64s(b.height)
        )),
    }
    for c in &b.cutouts {
        if let Some((center, radius)) = c.as_circle() {
            let center = down(center);
            s.push_str(&format!(
                " (gr_circle (center {} {}) (end {} {}) (stroke (width 0.05) (type solid)) (fill none) (layer \"Edge.Cuts\") (uuid {}))\n",
                f64s(center.x),
                f64s(center.y),
                f64s(center.x + radius),
                f64s(center.y),
                uuid(c.id, 1)
            ));
            continue;
        }
        let at = |name: &str, p: Point| {
            let p = down(p);
            format!("({name} {} {})", f64s(p.x), f64s(p.y))
        };
        for (i, segment) in board_edge::cutout_segments(c).iter().enumerate() {
            let (shape, ends) = match segment {
                board_edge::EdgeSegment::Line { from, to } => (
                    "gr_line",
                    format!("{} {}", at("start", *from), at("end", *to)),
                ),
                board_edge::EdgeSegment::Arc { from, to, arc } => (
                    "gr_arc",
                    format!(
                        "{} {} {}",
                        at("start", *from),
                        at("mid", arc.point_at(0.5)),
                        at("end", *to)
                    ),
                ),
            };
            s.push_str(&format!(
                " ({shape} {ends} (stroke (width 0.05) (type solid)) (layer \"Edge.Cuts\") (uuid {}))\n",
                uuid(c.id, 100 + i)
            ));
        }
    }
    s.push_str(")\n");
    Ok(s)
}

/// Copper layer entries of the layer table, top to bottom, with the classic
/// numbering: top 0, inner 1 to 30, bottom 31.
fn kicad_copper_layers(p: &Project) -> String {
    let count = p.copper_layer_count();
    let mut out = String::new();
    for i in 0..count {
        let ordinal = if i == 0 {
            0
        } else if i + 1 == count {
            31
        } else {
            u32::from(i)
        };
        if let Ok(layer) = pcbcraft_doc::Layer::from_index(i) {
            out.push_str(&format!(
                " ({ordinal} {} signal)",
                quote(&p.layer_name(layer))
            ));
        }
    }
    out
}

/// Stackup block for the setup section, written only when the project
/// records stack rows.
fn kicad_stackup(p: &Project) -> String {
    let rows = &p.board.layer_records;
    if rows.is_empty() {
        return String::new();
    }
    let first = rows.iter().position(|r| r.kind == "copper").unwrap_or(0);
    let mut out = String::from(" (stackup");
    for (i, r) in rows.iter().enumerate() {
        let side = if i < first { "Top" } else { "Bottom" };
        let kind = match r.kind.as_str() {
            "copper" => "copper".to_string(),
            "core" => "core".to_string(),
            "prepreg" => "prepreg".to_string(),
            "soldermask" => format!("{side} Solder Mask"),
            "silkscreen" => format!("{side} Silk Screen"),
            "paste" => format!("{side} Solder Paste"),
            _ => "user".to_string(),
        };
        out.push_str(&format!(
            " (layer {} (type {}) (thickness {})",
            quote(&r.name),
            quote(&kind),
            r.thickness
        ));
        if let Some(m) = &r.material {
            out.push_str(&format!(" (material {})", quote(m)));
        }
        if let Some(dk) = r.dk {
            out.push_str(&format!(" (epsilon_r {dk})"));
        }
        if let Some(df) = r.df {
            out.push_str(&format!(" (loss_tangent {df})"));
        }
        out.push(')');
    }
    out.push(')');
    out
}

/// The uuid node an object writes: the preserved source one when present,
/// else one made from the object id.
fn uuid_node(preserved: &pcbcraft_doc::PreservedSource, id: u64, kind: usize) -> String {
    preserved
        .nodes
        .iter()
        .find(|n| n.starts_with("(uuid"))
        .map(|n| n.trim().to_string())
        .unwrap_or_else(|| format!("(uuid {})", uuid(id, kind)))
}

/// Preserved nodes written inside the object that owns them; the uuid node is
/// written separately.
fn has_preserved_node(preserved: &pcbcraft_doc::PreservedSource, head: &str) -> bool {
    preserved
        .nodes
        .iter()
        .any(|n| n.trim_start().starts_with(head))
}

fn write_preserved_inline(s: &mut String, preserved: &pcbcraft_doc::PreservedSource) {
    for node in preserved.nodes.iter().filter(|n| !n.starts_with("(uuid")) {
        s.push(' ');
        s.push_str(node.trim());
    }
}

fn write_preserved(s: &mut String, preserved: &pcbcraft_doc::PreservedSource) {
    for node in &preserved.nodes {
        s.push_str(node);
        if !node.ends_with('\n') {
            s.push('\n');
        }
    }
}

/// Shape-specific pad expressions. A chamfered pad is a KiCad roundrect with
/// zero rounding plus chamfer corners. A custom pad is a rectangular anchor
/// inside one filled polygon primitive, so its copper is the polygon.
fn kicad_pad_shape_detail(g: &pcbcraft_library::FootprintPad) -> String {
    match g.shape_kind() {
        pcbcraft_library::PadShape::RoundRect { ratio } => format!(" (roundrect_rratio {ratio})"),
        pcbcraft_library::PadShape::Chamfered(c) => {
            let corners = [
                (c.corners.top_left, "top_left"),
                (c.corners.top_right, "top_right"),
                (c.corners.bottom_left, "bottom_left"),
                (c.corners.bottom_right, "bottom_right"),
            ]
            .into_iter()
            .filter(|(on, _)| *on)
            .map(|(_, name)| name)
            .collect::<Vec<_>>()
            .join(" ");
            format!(
                " (roundrect_rratio 0) (chamfer_ratio {}) (chamfer {corners})",
                c.ratio
            )
        }
        pcbcraft_library::PadShape::Custom { polygon } => format!(
            " (options (clearance outline) (anchor rect)) (primitives (gr_poly (pts{}) (width 0) (fill yes)))",
            polygon
                .iter()
                .map(|v| format!(" (xy {} {})", v.x, v.y))
                .collect::<String>()
        ),
        _ => String::new(),
    }
}
pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
fn preview_bounds(p: &Project, view: &str) -> (Point, Point) {
    let extend = |min: &mut Point, max: &mut Point, point: Point| {
        min.x = min.x.min(point.x);
        min.y = min.y.min(point.y);
        max.x = max.x.max(point.x);
        max.y = max.y.max(point.y);
    };
    if view == "pcb" {
        let mut min = Point::new(p.board.width, p.board.height);
        let mut max = Point::default();
        for g in p.graphics.iter().filter(|g| g.layer == "board") {
            for point in g.points.iter().flat_map(|pt| {
                g.outline()
                    .unwrap_or_else(|| vec![*pt])
                    .into_iter()
                    .chain(std::iter::once(*pt))
            }) {
                extend(&mut min, &mut max, point);
            }
        }
        for t in &p.board.texts {
            if t.position.x.is_finite() && t.position.y.is_finite() {
                extend(&mut min, &mut max, t.position);
            }
        }
        if min.x.is_finite() && max.x.is_finite() {
            return (
                Point::new(min.x.min(0.0), min.y.min(0.0)),
                Point::new(max.x.max(p.board.width), max.y.max(p.board.height)),
            );
        }
        return (Point::default(), Point::new(p.board.width, p.board.height));
    }
    let mut min = Point::new(f64::INFINITY, f64::INFINITY);
    let mut max = Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
    for c in p.components.iter().flat_map(|c| c.schematic_views()) {
        for point in c.drawing_points() {
            let point = c.position.offset(point.rotate(-c.rotation));
            extend(&mut min, &mut max, point);
        }
    }
    for w in &p.drawn_wires {
        for point in &w.points {
            extend(&mut min, &mut max, *point);
        }
    }
    for g in p.graphics.iter().filter(|g| g.layer == "schematic") {
        for point in &g.points {
            extend(&mut min, &mut max, *point);
        }
        if let Some(outline) = g.outline() {
            for point in outline {
                extend(&mut min, &mut max, point);
            }
        }
    }
    if !min.x.is_finite() || !min.y.is_finite() || !max.x.is_finite() || !max.y.is_finite() {
        return (Point::default(), Point::new(60.0, 40.0));
    }
    (min, max)
}
/// Edge.Cuts corner or vertex list for fabrication output: the traced
/// outline when the board has one, the plain rectangle otherwise.
fn board_edge_points(p: &Project) -> Vec<(f64, f64)> {
    match &p.board.outline {
        Some(o) => o.iter().map(|pt| (pt.x, pt.y)).collect(),
        None => vec![
            (0.0, 0.0),
            (p.board.width, 0.0),
            (p.board.width, p.board.height),
            (0.0, p.board.height),
        ],
    }
}

#[derive(Clone, Copy)]
struct ProjectDrillHit {
    /// Copper span of a blind or buried via; none for every other hole.
    via_span: Option<(u8, u8)>,
    d: u64,
    span: u64,
    x: f64,
    y: f64,
    ux: f64,
    uy: f64,
    plated: bool,
}

fn project_drill_hits(p: &Project) -> Result<Vec<ProjectDrillHit>, String> {
    const MAX_HITS: usize = 50_000;
    let mut hits = Vec::new();
    let push = |hit: ProjectDrillHit, hits: &mut Vec<ProjectDrillHit>| {
        hits.push(hit);
    };
    for v in &p.board.vias {
        if v.drill > 0.0 {
            push(
                ProjectDrillHit {
                    via_span: fab_export::partial_via_span(p, v),
                    d: (v.drill * 1_000.0).round() as u64,
                    span: 0,
                    x: v.position.x,
                    y: v.position.y,
                    ux: 0.0,
                    uy: 0.0,
                    plated: true,
                },
                &mut hits,
            );
        }
    }
    for h in &p.board.holes {
        let d = (h.diameter * 1_000.0).round() as u64;
        let span = if h.is_slot() {
            (h.start().distance(h.finish()) * 1_000.0).round() as u64
        } else {
            0
        };
        let (x, y, ux, uy) = if h.is_slot() {
            let center = h.center();
            let half = Point::new(
                (h.finish().x - h.start().x) / 2.0,
                (h.finish().y - h.start().y) / 2.0,
            );
            (center.x, center.y, half.x, half.y)
        } else {
            (h.position.x, h.position.y, 0.0, 0.0)
        };
        push(
            ProjectDrillHit {
                via_span: None,
                d,
                span,
                x,
                y,
                ux,
                uy,
                plated: false,
            },
            &mut hits,
        );
    }
    for f in &p.board.footprints {
        for pad in &f.pads {
            let Some(g) = pad.geometry.as_ref() else {
                continue;
            };
            let Some(drill) = g.drill.as_ref() else {
                continue;
            };
            let (wide, narrow) = (
                drill.size.x.max(drill.size.y),
                drill.size.x.min(drill.size.y),
            );
            let d = (narrow * 1_000.0).round() as u64;
            if d == 0 {
                continue;
            }
            let span = ((wide - narrow) * 1_000.0).round() as u64;
            let local = pad.offset.offset(drill.offset.rotate(-g.rotation));
            let world = f.place(local);
            let (ux, uy) = if span == 0 {
                (0.0, 0.0)
            } else {
                let axis = if drill.size.x >= drill.size.y {
                    Point::new((wide - narrow) / 2.0, 0.0)
                } else {
                    Point::new(0.0, (wide - narrow) / 2.0)
                };
                let dir = f.turn(axis.rotate(-g.rotation));
                (dir.x, dir.y)
            };
            push(
                ProjectDrillHit {
                    via_span: None,
                    d,
                    span,
                    x: world.x,
                    y: world.y,
                    ux,
                    uy,
                    plated: g.pad_type == "thru_hole",
                },
                &mut hits,
            );
        }
    }
    if hits.len() > MAX_HITS {
        return Err("gerber export exceeds the drill hit limit".into());
    }
    Ok(hits)
}

fn excellon_drill_file(
    hits: &[ProjectDrillHit],
    origin: Point,
    inch: bool,
    scale: f64,
    plated_filter: Option<bool>,
) -> Result<String, String> {
    type DrillHit = (f64, f64, f64, f64);
    let mut drills: BTreeMap<(u64, u64), Vec<DrillHit>> = BTreeMap::new();
    for hit in hits {
        if plated_filter.is_some_and(|plated| hit.plated != plated) || hit.via_span.is_some() {
            continue;
        }
        drills
            .entry((hit.d, hit.span))
            .or_default()
            .push((hit.x, hit.y, hit.ux, hit.uy));
    }
    let (drill_header, drill_prec) = if inch {
        ("INCH,TZ", 4)
    } else {
        ("METRIC,TZ", 3)
    };
    let mut drill = format!("M48\nFMAT,2\n{drill_header}\n");
    if drills.len() > 64 {
        return Err("drill export needs 64 or fewer distinct tools".into());
    }
    for (n, (d, _)) in drills.keys().enumerate() {
        drill.push_str(&format!(
            "T{}C{:.drill_prec$}\n",
            n + 1,
            *d as f64 / 1000.0 * scale
        ));
    }
    drill.push_str("%\nG90\nG05\n");
    for (n, holes) in drills.values().enumerate() {
        drill.push_str(&format!("T{}\n", n + 1));
        for (x, y, ux, uy) in holes {
            let (x, y) = (x - origin.x, y - origin.y);
            let (x, y) = (x * scale, y * scale);
            let (ux, uy) = (ux * scale, uy * scale);
            if ux == 0.0 && uy == 0.0 {
                drill.push_str(&format!("X{x:.drill_prec$}Y{y:.drill_prec$}\n"));
            } else {
                drill.push_str(&format!(
                    "X{a:.drill_prec$}Y{b:.drill_prec$}G85X{c:.drill_prec$}Y{d:.drill_prec$}\n",
                    a = x - ux,
                    b = y - uy,
                    c = x + ux,
                    d = y + uy
                ));
            }
        }
    }
    drill.push_str("M30\n");
    Ok(drill)
}

/// File label of one copper layer in the fabrication bundle, for example
/// `F.Cu`, `In1.Cu` or `B.Cu`. Inner layers use the project's own layer name
/// with anything outside letters, digits, `.` and `_` replaced by `_`.
///
/// # Rules
/// - `index` 0 is the top layer and `bottom` the last one; both have fixed labels.
/// - An empty cleaned name falls back to `In<index>.Cu`.
///
/// # Dependencies
/// - crates/doc/src/lib.rs Project::layer_name (the project's name for a layer)
///
/// # Do not
/// - Use the label to find a layer's position; the caller keeps the index.
pub(crate) fn copper_file_label(p: &Project, index: usize, bottom: usize) -> String {
    if index == 0 {
        "F.Cu".into()
    } else if index == bottom {
        "B.Cu".into()
    } else {
        let raw = pcbcraft_doc::Layer::from_index(index as u8)
            .map(|l| p.layer_name(l))
            .unwrap_or_else(|_| format!("In{index}.Cu"));
        let clean: String = raw
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '.' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        if clean.is_empty() {
            format!("In{index}.Cu")
        } else {
            clean
        }
    }
}

/// RS-274X copper/outline layers plus an Excellon drill file, as filename to
/// text. One copper file per copper layer (`pcb-F.Cu.gbr`, `pcb-In<n>.Cu.gbr`,
/// `pcb-B.Cu.gbr`) carries that layer's poured regions, tracks, via and pad
/// copper (`gerber_files_report` also returns the warnings); the outline
/// layer carries the board edge and circular cutouts; the drill file carries
/// every plated and unplated hole, round holes as single hits and oval holes
/// as routed slots. Every file is written in design coordinates as seen from
/// the top: no layer is mirrored, so back copper lines up with the drills.
pub fn gerber_files(p: &Project) -> Result<BTreeMap<String, String>, String> {
    gerber_files_at(p, &gerber_job::now_utc())
}

/// Verify the `%TF.MD5` attribute on one Gerber layer file.
pub fn assert_gerber_md5_valid(text: &str) -> Result<(), String> {
    gerber_fidelity::verify_gerber_md5(text)
}

/// The same fabrication files as `gerber_files`, with the creation date the
/// job file records given by the caller. Packages pass a fixed date so the
/// archive is byte-identical between runs.
pub fn gerber_files_at(p: &Project, creation: &str) -> Result<BTreeMap<String, String>, String> {
    let opts = GerberArcOptions::default_for(p, &serde_json::Value::Null);
    gerber_files_with_options(p, creation, opts).map(|(files, _report)| files)
}

/// Gerber fabrication bundle with arc policy and a sidecar arc report.
pub fn gerber_files_with_options(
    p: &Project,
    creation: &str,
    opts: GerberArcOptions,
) -> Result<(BTreeMap<String, String>, GerberArcReport), String> {
    gerber_files_core(p, creation, opts, gerber_pour::MAX_COPPER_LAYER_OPS)
        .map(|(files, report, _warnings)| (files, report))
}

/// `gerber_files` plus the warnings the export raised, for example a copper pour
/// that was left out because it did not fit the per-layer operation budget.
pub fn gerber_files_report(
    p: &Project,
    creation: &str,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    gerber_files_with_budget(p, creation, gerber_pour::MAX_COPPER_LAYER_OPS)
}

/// `gerber_files_report` with the per-layer operation budget stated by the
/// caller. The default budget is `MAX_COPPER_LAYER_OPS`; a smaller one lets a
/// test or a low-memory caller see the over-budget behaviour on a small board.
pub fn gerber_files_with_budget(
    p: &Project,
    creation: &str,
    max_ops: usize,
) -> Result<(BTreeMap<String, String>, Vec<String>), String> {
    let opts = GerberArcOptions::default_for(p, &serde_json::Value::Null);
    gerber_files_core(p, creation, opts, max_ops)
        .map(|(files, _report, warnings)| (files, warnings))
}

type GerberFilesOut = (BTreeMap<String, String>, GerberArcReport, Vec<String>);

fn gerber_files_core(
    p: &Project,
    creation: &str,
    opts: GerberArcOptions,
    max_ops: usize,
) -> Result<GerberFilesOut, String> {
    p.validate()?;
    let max_ops_limit = max_ops;
    let mut report = GerberArcReport::default();
    const MAX_OPS: usize = 100_000;
    const MAX_APERTURES: usize = 64;
    // An inch project gets imperial fabrication files; coordinates are still
    // stored in millimetres, so every written value is rescaled here.
    let inch = p.unit == "inch";
    let scale = if inch { 1.0 / 25.4 } else { 1.0 };
    #[allow(dead_code)]
    #[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
    enum Ap {
        Circle(u64),
        Rect(u64, u64),
        Obround(u64, u64),
        Round(u64, u64, u64),
        /// A track stroke, kept apart from a pad or via circle of the same
        /// diameter so the X2 aperture function names it a conductor.
        Track(u64),
        /// A via pad, kept apart from component pads of the same diameter.
        Via(u64),
        /// A disc that carries its own aperture function, such as an antipad,
        /// kept apart from a thermal pad of the same diameter.
        Named(u64, &'static str),
    }
    #[derive(Clone)]
    struct LayerFile {
        apertures: BTreeMap<Ap, u32>,
        /// X2 aperture function written before an aperture definition.
        ap_fn: BTreeMap<u32, &'static str>,
        /// Pad and shaped flashes keyed by aperture identity.
        shaped: BTreeMap<String, (u32, String)>,
        body: String,
        arcs: String,
        ops: usize,
        scale: f64,
        /// Drill origin in millimetres; coordinates are written relative to it.
        origin: Point,
        /// Operations the file may carry.
        limit: usize,
        /// Plain file label for error text, for example `F.Cu`.
        name: String,
        /// Warnings written as G04 comments after the header.
        notes: Vec<String>,
        /// Aperture selected last, so a select statement is written only on change.
        current: Option<u32>,
    }
    impl LayerFile {
        fn new(scale: f64, origin: Point, limit: usize) -> Self {
            Self::named(scale, "layer", origin, limit)
        }
        fn named(scale: f64, name: &str, origin: Point, limit: usize) -> Self {
            Self {
                apertures: BTreeMap::new(),
                ap_fn: BTreeMap::new(),
                shaped: BTreeMap::new(),
                body: String::new(),
                arcs: String::new(),
                ops: 0,
                scale,
                limit,
                name: name.to_owned(),
                origin,
                notes: Vec::new(),
                current: None,
            }
        }
        fn aperture_slots(&self) -> usize {
            self.apertures.len() + self.shaped.len()
        }
        /// Select an aperture with its own `D<code>*` statement; the combined
        /// select-and-operate form is deprecated and strict readers drop it.
        fn select(&mut self, code: u32) {
            if self.current != Some(code) {
                self.body.push_str(&format!("D{code}*\n"));
                self.current = Some(code);
            }
        }
        fn over_limit(&self) -> String {
            format!(
                "gerber export exceeds the object limit: layer {} needs more than {} operations; split the board's copper into fewer or smaller objects",
                self.name, self.limit
            )
        }
        fn code(&mut self, ap: Ap) -> Result<u32, String> {
            self.code_fn(ap, None)
        }
        fn code_fn(&mut self, ap: Ap, function: Option<&'static str>) -> Result<u32, String> {
            let ap = match (ap, function) {
                (Ap::Circle(d), Some(f)) => Ap::Named(d, f),
                (other, _) => other,
            };
            if let Some(code) = self.apertures.get(&ap) {
                if let Some(f) = function {
                    self.ap_fn.entry(*code).or_insert(f);
                }
                return Ok(*code);
            }
            if self.aperture_slots() >= MAX_APERTURES {
                return Err("gerber export needs more than 64 distinct apertures".into());
            }
            let code = 10 + self.aperture_slots() as u32;
            self.apertures.insert(ap, code);
            if let Some(f) = function {
                self.ap_fn.insert(code, f);
            }
            Ok(code)
        }
        fn code_shaped(
            &mut self,
            aperture: &gerber::Aperture,
            function: Option<&'static str>,
        ) -> Result<u32, String> {
            // The same shape under another aperture function is another aperture.
            let key = format!("{}|{}", aperture.key(), function.unwrap_or(""));
            if let Some((code, _)) = self.shaped.get(&key) {
                return Ok(*code);
            }
            if self.aperture_slots() >= MAX_APERTURES {
                return Err("gerber export needs more than 64 distinct apertures".into());
            }
            let code = 10 + self.aperture_slots() as u32;
            let mut block = String::new();
            if let Some(f) = function {
                block.push_str(&format!("%TA.AperFunction,{f}*%\n"));
            }
            block.push_str(&aperture.definition(code));
            self.shaped.insert(key, (code, block));
            Ok(code)
        }
        fn flash(&mut self, code: u32, x: f64, y: f64) -> Result<(), String> {
            self.ops += 1;
            if self.ops > self.limit {
                return Err(self.over_limit());
            }
            self.select(code);
            self.body.push_str(&format!(
                "X{}Y{}D03*\n",
                coordinate((x - self.origin.x) * self.scale),
                coordinate((y - self.origin.y) * self.scale)
            ));
            Ok(())
        }
        /// A clear-polarity flash. Write it before any dark copper, so it names
        /// a gap in the pour and erases nothing.
        fn flash_clear(&mut self, code: u32, x: f64, y: f64) -> Result<(), String> {
            self.body.push_str("%LPC*%\n");
            self.flash(code, x, y)?;
            self.body.push_str("%LPD*%\n");
            Ok(())
        }
        fn stroke(&mut self, code: u32, points: &[(f64, f64)], closed: bool) -> Result<(), String> {
            self.ops += points.len();
            if self.ops > self.limit {
                return Err(self.over_limit());
            }
            self.select(code);
            for (i, (x, y)) in points.iter().enumerate() {
                self.body.push_str(&format!(
                    "X{}Y{}D0{}*\n",
                    coordinate((x - self.origin.x) * self.scale),
                    coordinate((y - self.origin.y) * self.scale),
                    if i == 0 { 2 } else { 1 }
                ));
            }
            if closed && let Some((x, y)) = points.first() {
                self.body.push_str(&format!(
                    "X{}Y{}D01*\n",
                    coordinate((x - self.origin.x) * self.scale),
                    coordinate((y - self.origin.y) * self.scale)
                ));
            }
            Ok(())
        }
        #[allow(clippy::too_many_arguments)]
        fn arc_stroke(
            &mut self,
            code: u32,
            sx: f64,
            sy: f64,
            ex: f64,
            ey: f64,
            cx: f64,
            cy: f64,
            clockwise: bool,
        ) -> Result<(), String> {
            validate_gerber_arc(
                Point::new(sx, sy),
                Point::new(ex, ey),
                Point::new(cx, cy),
                clockwise,
            )?;
            self.ops += 1;
            if self.ops > MAX_OPS {
                return Err("gerber export exceeds the object limit".into());
            }
            self.select(code);
            self.body.push_str("G75*\n");
            self.body.push_str(&format!(
                "X{}Y{}D02*\nG0{}*\nX{}Y{}I{}J{}D01*\nG01*\n",
                coordinate((sx - self.origin.x) * self.scale),
                coordinate((sy - self.origin.y) * self.scale),
                if clockwise { 2 } else { 3 },
                coordinate((ex - self.origin.x) * self.scale),
                coordinate((ey - self.origin.y) * self.scale),
                coordinate((cx - sx) * self.scale),
                coordinate((cy - sy) * self.scale),
            ));
            Ok(())
        }
        fn fill(&mut self, code: u32, points: &[(f64, f64)]) -> Result<(), String> {
            self.ops += points.len();
            if self.ops > self.limit {
                return Err(self.over_limit());
            }
            self.select(code);
            self.body.push_str("G36*\n");
            for (i, (x, y)) in points.iter().enumerate() {
                self.body.push_str(&format!(
                    "X{}Y{}D0{}*\n",
                    coordinate((x - self.origin.x) * self.scale),
                    coordinate((y - self.origin.y) * self.scale),
                    if i == 0 { 2 } else { 1 }
                ));
            }
            // A region contour ends where it began.
            if let (Some((fx, fy)), Some((lx, ly))) = (points.first(), points.last())
                && (fx != lx || fy != ly)
            {
                self.body.push_str(&format!(
                    "X{}Y{}D01*\n",
                    coordinate((fx - self.origin.x) * self.scale),
                    coordinate((fy - self.origin.y) * self.scale)
                ));
            }
            self.body.push_str("G37*\n");
            Ok(())
        }
        fn finish(
            &self,
            creation: &str,
            name: &str,
            file_function: &str,
            polarity: &str,
            same_coordinates: bool,
        ) -> String {
            let mo = if self.scale != 1.0 {
                "%MOIN*%"
            } else {
                "%MOMM*%"
            };
            let mut head = format!("G04 {name} generated by PCBCraft *\n");
            for note in &self.notes {
                head.push_str(&format!("G04 {note} *\n"));
            }
            let mut rest = format!("%FSLAX46Y46*%\n{mo}\n");
            let mut defined: Vec<(u32, String)> = Vec::new();
            for (ap, code) in &self.apertures {
                let mut block = String::new();
                if let Some(f) = self.ap_fn.get(code) {
                    block.push_str(&format!("%TA.AperFunction,{f}*%\n"));
                } else if matches!(ap, Ap::Track(_)) {
                    block.push_str("%TA.AperFunction,Conductor,Cu*%\n");
                } else if matches!(ap, Ap::Via(_)) {
                    block.push_str("%TA.AperFunction,ViaPad*%\n");
                }
                match *ap {
                    Ap::Circle(d) | Ap::Track(d) | Ap::Via(d) | Ap::Named(d, _) => block.push_str(
                        &format!("%ADD{code}C,{:.6}*%\n", d as f64 / 1000.0 * self.scale),
                    ),
                    Ap::Rect(w, h) => block.push_str(&format!(
                        "%ADD{code}R,{:.6}X{:.6}*%\n",
                        w as f64 / 1000.0 * self.scale,
                        h as f64 / 1000.0 * self.scale
                    )),
                    Ap::Obround(w, h) => block.push_str(&format!(
                        "%ADD{code}O,{:.6}X{:.6}*%\n",
                        w as f64 / 1000.0 * self.scale,
                        h as f64 / 1000.0 * self.scale
                    )),
                    Ap::Round(w, h, r) => block.push_str(&format!(
                        "%ADD{code}R2,{} R1,{:.6}X{:.6} {r} 0 0*%\n",
                        if r * 2 == h {
                            "0".to_string()
                        } else {
                            format!("{:.6}", r as f64 / 1000.0 * self.scale)
                        },
                        w as f64 / 1000.0 * self.scale,
                        h as f64 / 1000.0 * self.scale
                    )),
                }
                defined.push((*code, block));
            }
            for (code, block) in self.shaped.values() {
                defined.push((*code, block.clone()));
            }
            defined.sort_by_key(|(code, _)| *code);
            for (_, block) in defined {
                rest.push_str(&block);
            }
            rest.push_str("%LPD*%\nG01*\n");
            rest.push_str(&self.body);
            rest.push_str(&self.arcs);
            rest.push_str("M02*\n");
            head.push_str(&gerber::x2_header(
                creation,
                file_function,
                Some(polarity),
                same_coordinates,
                None,
            ));
            head.push_str(&rest);
            gerber_fidelity::attach_gerber_md5_in_header(head)
        }
    }
    // One file per copper layer, top first. Copper layers beyond the two
    // outer ones are inner layers; the last one is the bottom.
    let layer_count = usize::from(p.copper_layer_count()).max(2);
    let bottom = layer_count - 1;
    let layer_label = |index: usize| -> String { copper_file_label(p, index, bottom) };
    let mut copper: Vec<LayerFile> = (0..layer_count)
        .map(|i| LayerFile::named(scale, &layer_label(i), p.board.drill_origin, max_ops_limit))
        .collect();
    let mut warnings: Vec<String> = Vec::new();
    // Pours first, so a clear-polarity hole never erases a track or pad that is
    // written after it. The fill is what ships: gaps round foreign copper,
    // thermal spokes and the island policy are already applied.
    let mut plane_flashes: Vec<(usize, pcbcraft_geom::Point, f64, &'static str)> = Vec::new();
    let mut pours: BTreeMap<usize, Vec<(u64, Vec<pcbcraft_geom::poly::Piece>)>> = BTreeMap::new();
    for z in &p.board.zones {
        if !z.filled {
            continue;
        }
        let index = usize::from(z.layer.index()).min(bottom);
        let fill = pcbcraft_doc::zone_fill(p, z)?;
        pours.entry(index).or_default().push((z.id, fill.pieces));
        for (at, diameter, function) in gerber_fidelity::plane_pour_aperture_flashes(p, z)? {
            plane_flashes.push((index, at, diameter, function));
        }
    }
    for (index, zones) in pours {
        let file = &mut copper[index];
        let code = file.code(Ap::Circle(1))?;
        // Antipad and relief discs come before every pour of the layer: a disc
        // written later could cut a neighbouring zone or the thermal spokes.
        for (_, at, diameter, function) in plane_flashes.iter().filter(|f| f.0 == index) {
            let w = (diameter * 1_000.0).round() as u64;
            let disc = file.code_fn(Ap::Circle(w.max(1)), Some(*function))?;
            file.flash_clear(disc, at.x, at.y)?;
        }
        // Every zone of the layer is thinned and checked against the layer
        // budget on its own, so one oversized pour cannot sink the rest.
        let mut layer_pieces: Vec<pcbcraft_geom::poly::Piece> = Vec::new();
        let mut used = file.ops;
        for (zone_id, pieces) in zones {
            let mut chosen: Option<Vec<pcbcraft_geom::poly::Piece>> = None;
            let mut best = usize::MAX;
            for tolerance in gerber_pour::TOLERANCES_MM {
                let thinned: Vec<pcbcraft_geom::poly::Piece> = pieces
                    .iter()
                    .filter_map(|piece| gerber_pour::simplify_piece(piece, tolerance))
                    .collect();
                let vertices: usize = thinned.iter().map(gerber_pour::piece_vertices).sum();
                best = vertices;
                if used.saturating_add(vertices) <= max_ops_limit {
                    used += vertices;
                    chosen = Some(thinned);
                    break;
                }
            }
            match chosen {
                Some(thinned) => layer_pieces.extend(thinned),
                None => {
                    let note = format!(
                        "Pour (zone {zone_id}) on {} was left out: it needs {best} operations at the coarsest tolerance and the layer allows {max_ops_limit}. Split the zone into smaller zones or raise its minimum width, then export again.",
                        file.name
                    );
                    file.notes.push(note.clone());
                    warnings.push(note);
                }
            }
        }
        // Containers first: a hole is cleared with LPC right after its piece,
        // which would also erase anything already written inside it.
        gerber_pour::order_containers_first(&mut layer_pieces);
        for piece in &layer_pieces {
            for (ring_index, ring) in piece.iter().enumerate() {
                let points: Vec<(f64, f64)> = ring.iter().map(|q| (q.x, q.y)).collect();
                if ring_index > 0 {
                    file.body.push_str("%LPC*%\n");
                }
                file.fill(code, &points)?;
                if ring_index > 0 {
                    file.body.push_str("%LPD*%\n");
                }
            }
        }
    }
    for t in &p.board.tracks {
        let index = usize::from(t.layer.index()).min(bottom);
        let file = &mut copper[index];
        let w = (t.width * 1_000.0).round() as u64;
        let code = file.code(Ap::Track(w.max(1)))?;
        if let Some(arc) = t.curve() {
            if opts.arcs {
                let (sx, sy) = (t.start.x, t.start.y);
                let (ex, ey) = (t.end.x, t.end.y);
                let (cx, cy) = (arc.center.x, arc.center.y);
                let clockwise = arc.sweep < 0.0;
                file.arc_stroke(code, sx, sy, ex, ey, cx, cy, clockwise)?;
                report.record_written();
            } else {
                let worst = gerber_arc::flatten_arc_worst(&arc, opts.max_deviation);
                report.record_flattened(worst);
                let points: Vec<(f64, f64)> = pcbcraft_doc::arc_polyline(&arc, opts.max_deviation)
                    .into_iter()
                    .map(|pt| (pt.x, pt.y))
                    .collect();
                file.stroke(code, &points, false)?;
            }
        } else {
            file.stroke(code, &[(t.start.x, t.start.y), (t.end.x, t.end.y)], false)?;
        }
    }
    for f in &p.board.footprints {
        for pad in &f.pads {
            let Some(g) = pad.geometry.as_ref() else {
                continue;
            };
            if g.pad_type == "unplated" {
                continue;
            }
            let world = f.pad_world_position(pad);
            let through = g.pad_type == "thru_hole" || g.drill.is_some();
            let layers = f.pad_geometry_layers(pad);
            let on_back = f.board_side() == pcbcraft_doc::Layer::Back
                || (!layers.is_empty() && !layers.iter().any(|l| l.starts_with("F.")));
            let targets: Vec<usize> = if through {
                (0..layer_count).collect()
            } else if on_back {
                vec![bottom]
            } else {
                vec![0]
            };
            for index in targets {
                let aperture = gerber::pad_aperture(pad, world, f, |point| point)?;
                let function = gerber_fidelity::pad_copper_aperture_function(
                    p,
                    pcbcraft_doc::Layer::from_index(index as u8)?,
                    f,
                    pad,
                );
                let code = copper[index].code_shaped(&aperture, function)?;
                copper[index].flash(code, world.x, world.y)?;
            }
        }
    }
    for v in &p.board.vias {
        let d = (v.diameter * 1_000.0).round() as u64;
        let ap = Ap::Via(d.max(1));
        for layer in p.via_span_layers(v) {
            if !p.via_conducting_layers(v).contains(&layer) {
                continue;
            }
            if p.remove_unused_inner_pads_enabled()
                && !p.copper_layer_is_end(layer)
                && !pcbcraft_doc::fill::plated_item_connected_on_layer(
                    p,
                    v.net,
                    v.position,
                    v.diameter / 2.0,
                    layer,
                )
            {
                continue;
            }
            let index = usize::from(layer.index()).min(bottom);
            let code = copper[index].code(ap.clone())?;
            copper[index].flash(code, v.position.x, v.position.y)?;
        }
    }
    let mut outline = LayerFile::new(scale, p.board.drill_origin, max_ops_limit);
    let edge_code = outline.code(Ap::Circle(100))?;
    if let Some(points) = &p.board.outline {
        if opts.arcs {
            for i in 0..points.len() {
                let a = points[i];
                let b = points[(i + 1) % points.len()];
                if let Some(arc) = pcbcraft_doc::segment_arc(points, &p.board.outline_arcs, i) {
                    let clockwise = arc.sweep < 0.0;
                    outline.arc_stroke(
                        edge_code,
                        a.x,
                        a.y,
                        b.x,
                        b.y,
                        arc.center.x,
                        arc.center.y,
                        clockwise,
                    )?;
                    report.record_written();
                } else {
                    outline.stroke(edge_code, &[(a.x, a.y), (b.x, b.y)], false)?;
                }
            }
        } else {
            for i in 0..points.len() {
                if let Some(arc) = pcbcraft_doc::segment_arc(points, &p.board.outline_arcs, i) {
                    let worst = gerber_arc::flatten_arc_worst(&arc, opts.max_deviation);
                    report.record_flattened(worst);
                }
            }
            let flat: Vec<(f64, f64)> =
                pcbcraft_doc::flatten_outline(points, &p.board.outline_arcs, opts.max_deviation)
                    .into_iter()
                    .map(|pt| (pt.x, pt.y))
                    .collect();
            outline.stroke(edge_code, &flat, true)?;
        }
    } else {
        outline.stroke(edge_code, &board_edge_points(p), true)?;
    }
    for c in &p.board.cutouts {
        let Some((center, radius)) = c.as_circle() else {
            if opts.arcs {
                let (draws, ops) =
                    board_edge::gerber_segments(scale, &board_edge::cutout_segments(c))?;
                outline.ops += ops;
                if outline.ops > MAX_OPS {
                    return Err("gerber export exceeds the object limit".into());
                }
                outline.arcs.push_str(&draws);
                report.record_written();
            } else {
                let ring: Vec<(f64, f64)> = c
                    .ring(pcbcraft_doc::CUTOUT_CHORD_ERROR)
                    .iter()
                    .map(|q| (q.x, q.y))
                    .collect();
                outline.stroke(edge_code, &ring, true)?;
                report.record_flattened(pcbcraft_doc::CUTOUT_CHORD_ERROR);
            }
            continue;
        };
        if opts.arcs {
            outline.ops += 1;
            if outline.ops > MAX_OPS {
                return Err("gerber export exceeds the object limit".into());
            }
            outline.arcs.push_str(&format!(
                "G75*\nX{x}Y{y}D02*\nG02*\nX{x}Y{y}I{}J{}D01*\nG01*\n",
                coordinate(radius * scale),
                0,
                x = coordinate((center.x - radius) * scale),
                y = coordinate(center.y * scale),
            ));
            report.record_written();
        } else {
            let n = 32;
            let ring: Vec<(f64, f64)> = (0..=n)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / n as f64;
                    (center.x + radius * a.cos(), center.y + radius * a.sin())
                })
                .collect();
            outline.stroke(edge_code, &ring, false)?;
            report.record_flattened(radius * (1.0 - (std::f64::consts::PI / n as f64).cos()));
        }
    }
    let hits = project_drill_hits(p)?;
    let origin = p.board.drill_origin;
    let plated_drill = excellon_drill_file(&hits, origin, inch, scale, Some(true))?;
    let npth_drill = excellon_drill_file(&hits, origin, inch, scale, Some(false))?;
    let drill_map = fab_export::drill_map_plot_at(p, creation)?;
    let mut files = BTreeMap::new();
    for (index, file) in copper.iter().enumerate() {
        let layer = pcbcraft_doc::Layer::from_index(index as u8)?;
        let file_function = fab_layers::copper_gerber_file_function(p, layer);
        let comment = if p.copper_layer_count() <= 2 && index == 0 {
            "front copper layer".to_owned()
        } else if index == bottom {
            "back copper layer".to_owned()
        } else {
            format!(
                "{} copper layer",
                fab_layers::copper_fabrication_label(p, layer).to_ascii_lowercase()
            )
        };
        files.insert(
            format!("pcb-{}.gbr", file.name),
            file.finish(creation, &comment, &file_function, "Positive", true),
        );
    }
    // Mask and paste come from the one fabrication writer in `fab_export`
    // (copied in below); silkscreen is written here.
    for (layer, name) in [
        (pcbcraft_doc::Layer::Front, "F"),
        (pcbcraft_doc::Layer::Back, "B"),
    ] {
        files.insert(
            format!("pcb-{name}.SilkS.gbr"),
            gerber::gerber_silk_at(p, layer, creation)?,
        );
    }
    files.insert(
        "pcb-Edge.gbr".into(),
        outline.finish(creation, "board outline", "Profile,NP", "Positive", true),
    );
    files.insert("pcb-DrillMap.gbr".into(), drill_map);
    files.insert("pcb-Plated.drl".into(), plated_drill.clone());
    files.insert("pcb-NPTH.drl".into(), npth_drill.clone());
    for (name, text) in drawn::gerber_layer_files(p)? {
        files.insert(name, text);
    }
    for (name, text) in assembly_profiles::gerber_component_layers(p, None)? {
        files.insert(name, text);
    }
    let stack_masks = gerber_fidelity::mask_stack_gerber_files_at(p, creation)?;
    let skip_fab_masks = gerber_fidelity::fab_soldermask_keys_superseded_by_stack(p);
    let extras = fab_export::gerber_files_at(p, creation)?;
    for key in [
        "pcb-F.Mask.gbr",
        "pcb-B.Mask.gbr",
        "pcb-F.Paste.gbr",
        "pcb-B.Paste.gbr",
        "pcb-Plated.drl",
        "pcb-NPTH.drl",
        "pcb-Rout.drl",
    ] {
        if skip_fab_masks.contains(&key) {
            continue;
        }
        if let Some(text) = extras.get(key) {
            files.insert(key.to_string(), text.clone());
        }
    }
    for (key, text) in &extras {
        if key.starts_with("pcb-Drill-L") || key.starts_with("pcb-BackDrill-") {
            files.insert(key.clone(), text.clone());
        }
    }
    if !files.contains_key("pcb-NPTH.drl") {
        files.insert("pcb-NPTH.drl".into(), npth_drill);
    }
    if !files.contains_key("pcb-Plated.drl") {
        files.insert("pcb-Plated.drl".into(), plated_drill);
    }
    for (name, text) in stack_masks {
        files.insert(name, text);
    }
    if gerber_fidelity::board_needs_viafill(p) {
        files.insert(
            "pcb-Viafill.gbr".into(),
            gerber_fidelity::gerber_viafill_at(p, creation)?,
        );
    }
    // One design origin for every layer: the drill writers already subtract
    // the drill origin, so every other Gerber file is moved by the same amount.
    let shift = |v: f64| gerber::coordinate(v * scale);
    let (dx, dy) = (shift(origin.x), shift(origin.y));
    for (name, text) in files.iter_mut() {
        if !name.ends_with(".gbr") || name == "pcb-DrillMap.gbr" {
            continue;
        }
        // Copper layers and edge already carry the origin in their LayerFile;
        // shifting them again would double-apply it.
        if name.ends_with(".Cu.gbr") || name == "pcb-Edge.gbr" {
            continue;
        }
        *text = gerber_origin::shift_gerber(text, dx, dy);
    }
    // The job file is built from the files that exist, so it lists itself
    // last and never drifts from the package it travels in.
    let job = gerber_job::gerber_job_at(p, &files, creation)?;
    files.insert("pcb-job.gbrjob".into(), job);
    files.insert("gerber-arc-report.txt".into(), report.to_text());
    let mut names: Vec<String> = files.keys().cloned().collect();
    names.push("README-fabrication.txt".into());
    names.sort();
    let mut readme = fab_export::fab_readme_text(p, &names, None)?;
    if !warnings.is_empty() {
        readme.push_str("\nExport warnings\n");
        for warning in &warnings {
            readme.push_str(&format!("- {warning}\n"));
        }
    }
    files.insert("README-fabrication.txt".into(), readme);
    Ok((files, report, warnings))
}

/// Gerber drill-map layer with one marker per tool and a legend table.
pub fn drill_map_plot(p: &Project) -> Result<String, String> {
    fab_export::drill_map_plot(p)
}

/// Plain-text fabrication readme for the gerber bundle.
pub fn fab_readme_text(
    p: &Project,
    file_names: &[String],
    variant: Option<&str>,
) -> Result<String, String> {
    fab_export::fab_readme_text(p, file_names, variant)
}

/// Generic CSV bill of materials. Identical parts share one row.
/// References join with `, `. Requested keys become extra columns after Quantity.
/// With no request, the columns the project defines print under their labels.
/// # Rules
/// - Same columns as the Export dialog default flavour.
/// - Parts the variant marks DNP are skipped; use [`bom_artifact_csv`] to list them.
/// - Property keys must be 1 to 64 bytes. At most 16 keys.
/// # Dependencies
/// - crates/io/src/bom_sheet.rs (rows, columns, reference ranges)
/// # Do not
/// - Add summary or DNP section lines here. `bom_artifact_csv` owns that flavour.
pub fn bom_csv(p: &Project, fields: &[String], variant: Option<&str>) -> Result<String, String> {
    bom_csv_with_dnp(p, fields, variant, BomDnp::Exclude)
}

/// Generic CSV bill of materials with explicit DNP handling.
///
/// # Rules
/// - Same columns and grouping as [`bom_csv`].
/// - Only [`BomDnp::Exclude`] is supported; [`BomDnp::List`] is refused.
/// - To list DNP parts in their own section, use [`bom_artifact_csv`].
pub fn bom_csv_with_dnp(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
) -> Result<String, String> {
    if dnp == BomDnp::List {
        return Err(
            "dnp: list is not supported for the plain bill CSV; use bom_artifact_csv or a grouped package"
                .into(),
        );
    }
    let keys: Vec<String> = if fields.is_empty() {
        p.bom_fields.iter().map(|f| f.key.clone()).collect()
    } else {
        fields.to_vec()
    };
    bom_sheet::bom_sheet_generic_csv_for_project(
        p,
        &BomSheetParams {
            fields: keys,
            variant: variant.map(str::to_owned),
            ids: vec![],
            group: true,
            skip_variant_dnp: matches!(dnp, BomDnp::Exclude),
        },
    )
}

/// One row of a bill of materials.
///
/// # What
/// A grouped line of identical parts: the references that share the same value,
/// footprint, manufacturer part number and requested properties.
///
/// # Why
/// The bill of materials groups identical parts so the buyer orders once per
/// unique combination instead of once per reference.
///
/// # Rules
/// - `quantity` equals `references.len()`.
/// - `references` is sorted by natural key.
/// - `distributor_pns` is deduplicated and sorted.
/// - No panic paths: all arithmetic is checked or saturating.
///
/// # Dependencies
/// - crates/doc/src/lib.rs for `Component` and `Project`
///
/// # Do not
/// - Do not reformat references here; `bom_reference_ranges` does that.
#[derive(Clone, Debug)]
pub struct BomLine {
    /// Designators of the identical parts this line covers, naturally sorted.
    pub references: Vec<String>,
    /// How many parts this line covers, equal to the reference count.
    pub quantity: usize,
    /// The value printed on the board for these parts.
    pub value: String,
    /// The footprint each part uses, library:definition or the fallback text.
    pub footprint: String,
    /// The manufacturer name read from the part fields.
    pub manufacturer: String,
    /// The manufacturer part number read from the part fields.
    pub mpn: String,
    /// Distributor part numbers seen on these parts, deduplicated and sorted.
    pub distributor_pns: Vec<String>,
    /// Values for the extra property columns, in the order of the columns.
    pub property_values: Vec<String>,
    /// Why the build leaves this part off, when the row is in the DNP section.
    pub omit_reason: String,
    /// The first value to try, when the row is in the DNP section.
    pub omit_first_value: String,
    /// Risk if the wrong choice is fitted, when the row is in the DNP section.
    pub omit_risk: String,
}

/// How to treat parts the variant marks as DNP.
///
/// # What
/// Controls whether DNP parts appear in the bill of materials.
///
/// # Why
/// Some workflows want DNP parts listed for reference; others want them
/// excluded entirely.
///
/// # Rules
/// - `List` is the default and shows DNP parts.
/// - `Exclude` removes DNP parts from the output.
///
/// # Dependencies
/// - `crates/doc/src/lib.rs` for `Variant`.
///
/// # Do not
/// - Do not change the serde representation; it is part of the API.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BomDnp {
    /// Show DNP parts in their own section after the assembled lines.
    #[default]
    List,
    /// Leave DNP parts out of the written artifact entirely.
    Exclude,
}

/// The assembled bill of materials for a project.
///
/// # What
/// The grouped lines of parts, the DNP lines, and the total part count.
///
/// # Why
/// This is the canonical in-memory representation of a bill of materials that
/// can be rendered to CSV, JSON, or any other format.
///
/// # Rules
/// - `lines` contains the assembled build.
/// - `dnp_lines` contains parts the variant marks DNP, always collected.
/// - `part_count` is the sum of quantities over `lines`.
///
/// # Dependencies
/// - crates/doc/src/lib.rs for `Component` and `Project`
///
/// # Do not
/// - Do not mutate this after construction; it is immutable by convention.
#[derive(Clone, Debug)]
pub struct BomArtifact {
    /// The lines of the assembled build, one per unique part.
    pub lines: Vec<BomLine>,
    /// The lines the chosen build variant marks do not populate.
    pub dnp_lines: Vec<BomLine>,
    /// The total number of parts across the assembled lines.
    pub part_count: usize,
}

/// Join designators into a compact string with range notation.
///
/// # What
/// Groups references by prefix and prints consecutive runs as ranges.
///
/// # Why
/// `R1,R2,R3,R4` becomes `R1-R4`, making the bill of materials readable.
///
/// # Rules
/// - Groups by leading alphabetic prefix.
/// - Sorts numerically by trailing digits.
/// - Runs of 3 or more consecutive integers become `PREFIXa-PREFIXb`.
/// - Pairs and singletons print as-is.
/// - Distinct designators print once.
/// - No panic paths: all arithmetic is checked.
///
/// # Dependencies
/// - crates/io/src/lib.rs for the bill writers that print these ranges.
///
/// # Do not
/// - Do not change the range threshold; it is part of the API.
pub(crate) fn bom_reference_ranges(refs: &[String]) -> String {
    if refs.is_empty() {
        return String::new();
    }
    let mut groups: BTreeMap<String, Vec<(u64, String)>> = BTreeMap::new();
    for r in refs {
        let (prefix, digits) = split_reference(r);
        groups.entry(prefix).or_default().push((digits, r.clone()));
    }
    let mut parts: Vec<String> = Vec::new();
    for (_prefix, mut entries) in groups {
        entries.sort_by_key(|e| e.0);
        let mut i = 0;
        while i < entries.len() {
            let start_ref = entries[i].1.clone();
            let mut j = i + 1;
            while j < entries.len()
                && entries[j - 1]
                    .0
                    .checked_add(1)
                    .is_some_and(|n| entries[j].0 == n)
            {
                j += 1;
            }
            let end_ref = entries[j - 1].1.clone();
            if j - i >= 3 {
                parts.push(format!("{start_ref}-{end_ref}"));
            } else {
                for entry in &entries[i..j] {
                    parts.push(entry.1.clone());
                }
            }
            i = j;
        }
    }
    parts.join("; ")
}

fn split_reference(r: &str) -> (String, u64) {
    let mut prefix = String::new();
    let mut digits: u64 = 0;
    let mut in_digits = false;
    for ch in r.chars() {
        if ch.is_ascii_digit() {
            in_digits = true;
            digits = digits
                .checked_mul(10)
                .and_then(|d| d.checked_add(ch.to_digit(10).unwrap_or(0) as u64))
                .unwrap_or(u64::MAX);
        } else if in_digits {
            break;
        } else {
            prefix.push(ch);
        }
    }
    (prefix, digits)
}

/// Compute the bill of materials rows for a project.
///
/// # What
/// Groups components by value, footprint, MPN and requested properties.
///
/// # Why
/// This is the core bill of materials computation that all exporters use.
///
/// # Rules
/// - Validates the project first.
/// - At most 16 extra property keys.
/// - Each key 1 to 64 bytes.
/// - At most 4096 components.
/// - Resolves the variant and applies DNP and footprint swaps.
/// - Groups by value, footprint, MPN and property values.
/// - No panic paths: all arithmetic is checked or saturating.
///
/// # Dependencies
/// - crates/io/src/bom_sheet.rs for validation and variant resolution
/// - crates/doc/src/lib.rs for `Component` and `Project`
///
/// # Do not
/// - Do not change the grouping rule; it is part of the API.
pub fn bom_rows(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
) -> Result<BomArtifact, String> {
    bom_rows_grouped(p, fields, variant, true)
}

/// Compute the bill of materials rows for a project, optionally leaving each
/// component on its own line when `group` is false.
///
/// # What
/// Collects assembled and DNP rows, either grouped by value, footprint, MPN
/// and requested properties, or one row per component.
///
/// # Why
/// Artifact settings can turn grouping off to list one row per reference.
///
/// # Rules
/// - Same validation, variant resolution and field limits as `bom_rows`.
/// - When `group` is false, each component becomes its own line with quantity 1.
///
/// # Dependencies
/// - crates/io/src/bom_sheet.rs for validation and variant resolution
/// - crates/doc/src/lib.rs for `Component` and `Project`
///
/// # Do not
/// - Do not change the grouped key for populated rows when `group` is true.
pub fn bom_rows_grouped(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    group: bool,
) -> Result<BomArtifact, String> {
    p.validate()?;
    if fields.len() > 16 {
        return Err("a bill of materials lists at most 16 properties".into());
    }
    for key in fields {
        if key.is_empty() || key.len() > 64 {
            return Err("property names must be 1 to 64 bytes".into());
        }
    }
    if p.components.len() > 4096 {
        return Err("a bill of materials lists at most 4096 parts".into());
    }
    let variant = resolve_bom_variant(p, variant)?;
    let keys: Vec<String> = if fields.is_empty() {
        p.bom_fields.iter().map(|f| f.key.clone()).collect()
    } else {
        fields.to_vec()
    };
    type BomRowKey = (String, String, String, Vec<String>, String);
    let mut groups: BTreeMap<BomRowKey, BomGroup> = BTreeMap::new();
    let mut dnp_groups: BTreeMap<BomRowKey, BomGroup> = BTreeMap::new();
    for c in &p.components {
        if !c.in_bom() {
            continue;
        }
        let footprint = component_footprint_export(c, variant);
        let manufacturer = c.bom_value("Manufacturer");
        let mpn = c.bom_value("MPN");
        let distributor_pn = c.bom_value("Distributor PN");
        let property_values: Vec<String> = keys.iter().map(|key| c.bom_value(key)).collect();
        let is_dnp = variant.is_some_and(|v| v.dnp.contains(&c.id)) || c.field_marks_left_off();
        let apart = if group {
            if is_dnp {
                variant
                    .and_then(|v| v.omitted_parts.get(&c.id))
                    .filter(|rec| !rec.is_empty())
                    .map(|rec| {
                        format!(
                            "{}\0{}\0{}",
                            rec.reason.as_deref().unwrap_or(""),
                            rec.first_value.as_deref().unwrap_or(""),
                            rec.risk.as_deref().unwrap_or("")
                        )
                    })
                    .unwrap_or_default()
            } else {
                String::new()
            }
        } else {
            format!("{}\0{}", c.reference, c.id)
        };
        let key = (c.value.clone(), footprint, mpn, property_values, apart);
        let entry = if is_dnp {
            dnp_groups.entry(key).or_default()
        } else {
            groups.entry(key).or_default()
        };
        if !manufacturer.is_empty() && entry.manufacturer.is_empty() {
            entry.manufacturer = manufacturer;
        }
        if !distributor_pn.is_empty() {
            entry.distributor_pns.insert(distributor_pn);
        }
        entry.references.push(c.reference.clone());
        entry.component_ids.push(c.id);
    }
    let lines = build_bom_lines(groups, variant, false);
    let dnp_lines = build_bom_lines(dnp_groups, variant, true);
    let part_count = lines
        .iter()
        .fold(0usize, |acc, line| acc.saturating_add(line.quantity));
    Ok(BomArtifact {
        lines,
        dnp_lines,
        part_count,
    })
}

/// One bill of materials group while rows are being collected.
#[derive(Default)]
struct BomGroup {
    references: Vec<String>,
    component_ids: Vec<u64>,
    manufacturer: String,
    distributor_pns: BTreeSet<String>,
}

fn build_bom_lines(
    groups: BTreeMap<(String, String, String, Vec<String>, String), BomGroup>,
    variant: Option<&Variant>,
    attach_omit_fields: bool,
) -> Vec<BomLine> {
    let mut lines: Vec<BomLine> = Vec::new();
    for ((value, footprint, mpn, property_values, _), group) in groups {
        let mut references = group.references;
        references.sort_by(|a, b| natural_key(a, b));
        let quantity = references.len();
        let (omit_reason, omit_first_value, omit_risk) = if attach_omit_fields {
            omitted_part_strings(variant, &group.component_ids)
        } else {
            (String::new(), String::new(), String::new())
        };
        lines.push(BomLine {
            references,
            quantity,
            value,
            footprint,
            manufacturer: group.manufacturer,
            mpn,
            distributor_pns: group.distributor_pns.into_iter().collect(),
            property_values,
            omit_reason,
            omit_first_value,
            omit_risk,
        });
    }
    lines
}

fn omitted_part_strings(
    variant: Option<&Variant>,
    component_ids: &[u64],
) -> (String, String, String) {
    let Some(v) = variant else {
        return (String::new(), String::new(), String::new());
    };
    let Some(id) = component_ids.first() else {
        return (String::new(), String::new(), String::new());
    };
    let Some(rec) = v.omitted_parts.get(id) else {
        return (String::new(), String::new(), String::new());
    };
    (
        rec.reason.clone().unwrap_or_default(),
        rec.first_value.clone().unwrap_or_default(),
        rec.risk.clone().unwrap_or_default(),
    )
}

fn natural_key(a: &str, b: &str) -> std::cmp::Ordering {
    let (a_prefix, a_digits, a_full) = split_reference_key(a);
    let (b_prefix, b_digits, b_full) = split_reference_key(b);
    a_prefix
        .cmp(&b_prefix)
        .then(a_digits.cmp(&b_digits))
        .then(a_full.cmp(&b_full))
}

fn split_reference_key(r: &str) -> (String, u64, String) {
    let mut prefix = String::new();
    let mut digits: u64 = 0;
    let mut in_digits = false;
    for ch in r.chars() {
        if ch.is_ascii_digit() {
            in_digits = true;
            digits = digits
                .saturating_mul(10)
                .saturating_add(ch.to_digit(10).unwrap_or(0) as u64);
        } else if in_digits {
            break;
        } else {
            prefix.push(ch);
        }
    }
    (prefix, digits, r.to_string())
}

fn bom_artifact_row(line: &BomLine) -> Vec<String> {
    let mut row = vec![
        bom_reference_ranges(&line.references),
        line.quantity.to_string(),
        line.value.clone(),
        line.footprint.clone(),
        line.manufacturer.clone(),
        line.mpn.clone(),
        line.distributor_pns.join("; "),
    ];
    row.extend(line.property_values.iter().cloned());
    row
}

/// Build the header and body rows shared by the CSV and workbook writers.
///
/// The header is the fixed columns plus every property label from the project
/// or the explicit field list. Each body row is one consolidated part with its
/// designator range, quantity, value, footprint, manufacturer, MPN, distributor
/// part numbers and property values. When the DNP mode is List, the DNP parts
/// are appended after the normal rows. A summary row is always the last row.
///
/// # Rules
///
/// - The header and body are returned as separate vectors so callers can
///   serialize them in different formats.
/// - Property columns use the same key selection rule as bom_rows.
/// - Reason, first value and risk columns appear only when DNP rows are listed
///   and at least one omitted part has text for them.
///
/// # Dependencies
///
/// - crates/io/src/bom_sheet.rs for bom_rows
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
///
/// - Add formatting or escaping; callers do that per their format.
pub fn bom_artifact_table(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    bom_artifact_table_grouped(p, fields, variant, dnp, true)
}

/// Build the header and body rows shared by the CSV and workbook writers,
/// optionally leaving each component on its own row when `group` is false.
///
/// # Rules
/// - Same columns, DNP handling and summary row as `bom_artifact_table`.
/// - Passes `group` through to `bom_rows_grouped`.
///
/// # Dependencies
/// - crates/io/src/bom_sheet.rs for bom_rows_grouped
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
/// - Add formatting or escaping; callers do that per their format.
pub fn bom_artifact_table_grouped(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
    group: bool,
) -> Result<(Vec<String>, Vec<Vec<String>>), String> {
    let artifact = bom_rows_grouped(p, fields, variant, group)?;
    let columns = bom_field_columns(p, fields)?;
    let mut header = vec![
        "Designator".to_string(),
        "Quantity".to_string(),
        "Value".to_string(),
        "Footprint".to_string(),
        "Manufacturer".to_string(),
        "MPN".to_string(),
        "Distributor PN".to_string(),
    ];
    for (_, label) in &columns {
        header.push(label.clone());
    }
    let include_omit_columns = dnp == BomDnp::List
        && artifact.dnp_lines.iter().any(|line| {
            !line.omit_reason.is_empty()
                || !line.omit_first_value.is_empty()
                || !line.omit_risk.is_empty()
        });
    if include_omit_columns {
        header.push("Reason".into());
        header.push("First value to try".into());
        header.push("Risk".into());
    }
    let mut rows = Vec::new();
    for line in &artifact.lines {
        let mut row = bom_artifact_row(line);
        if include_omit_columns {
            row.push(String::new());
            row.push(String::new());
            row.push(String::new());
        }
        rows.push(row);
    }
    if dnp == BomDnp::List && !artifact.dnp_lines.is_empty() {
        rows.push(vec!["DNP".to_string()]);
        for line in &artifact.dnp_lines {
            let mut row = bom_artifact_row(line);
            if include_omit_columns {
                row.push(line.omit_reason.clone());
                row.push(line.omit_first_value.clone());
                row.push(line.omit_risk.clone());
            }
            rows.push(row);
        }
    }
    rows.push(vec![format!(
        "# {} lines, {} parts",
        artifact.lines.len(),
        artifact.part_count
    )]);
    Ok((header, rows))
}

/// Write the bill of materials as a CSV string.
///
/// This follows the bom_csv column flavour and adds the DNP section and the
/// summary line. Each cell is quoted when it contains a comma, quote or
/// newline. The header row is always present.
///
/// # Rules
///
/// - Rows are terminated with a newline.
/// - The DNP section is included only when the dnp mode is List.
///
/// # Dependencies
///
/// - crates/io/src/bom_sheet.rs for bom_rows
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
///
/// - Add a BOM or change the line ending.
pub fn bom_artifact_csv(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
) -> Result<String, String> {
    bom_artifact_csv_grouped(p, fields, variant, dnp, true)
}

/// Write the bill of materials as a CSV string, optionally leaving each
/// component on its own row when `group` is false.
///
/// # Rules
/// - Same quoting, DNP section and summary line as `bom_artifact_csv`.
///
/// # Dependencies
/// - crates/io/src/bom_sheet.rs for bom_rows_grouped
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
/// - Add a BOM or change the line ending.
pub fn bom_artifact_csv_grouped(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
    group: bool,
) -> Result<String, String> {
    let (header, rows) = bom_artifact_table_grouped(p, fields, variant, dnp, group)?;
    let mut out = String::new();
    out.push_str(
        &header
            .iter()
            .map(|cell| csv_cell(cell))
            .collect::<Vec<_>>()
            .join(","),
    );
    out.push('\n');
    for row in rows {
        out.push_str(
            &row.iter()
                .map(|cell| csv_cell(cell))
                .collect::<Vec<_>>()
                .join(","),
        );
        out.push('\n');
    }
    Ok(out)
}

/// Write the bill of materials as an XLSX workbook.
///
/// This is the spreadsheet workbook flavour, a stored zip written with
/// crate::zip_entries. The workbook has one sheet named "Bill of Materials"
/// with the header row bold. No compression library is used.
///
/// # Rules
///
/// - The sheet is limited to 702 columns and 65536 rows.
/// - All cells are inline strings.
///
/// # Dependencies
///
/// - crates/io/src/bom_sheet.rs for bom_rows
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
///
/// - Add compression or change the zip entry order.
pub fn bom_xlsx(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
) -> Result<Vec<u8>, String> {
    bom_xlsx_grouped(p, fields, variant, dnp, true)
}

/// Write the bill of materials as an XLSX workbook, optionally leaving each
/// component on its own row when `group` is false.
///
/// # Rules
/// - Same sheet limits, inline strings and zip entries as `bom_xlsx`.
///
/// # Dependencies
/// - crates/io/src/bom_sheet.rs for bom_rows_grouped
/// - crates/io/src/lib.rs for `bom_reference_ranges` and `BomDnp`
/// - crates/doc/src/lib.rs for `Project`
///
/// # Do not
/// - Add compression or change the zip entry order.
pub fn bom_xlsx_grouped(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    dnp: BomDnp,
    group: bool,
) -> Result<Vec<u8>, String> {
    let (header, rows) = bom_artifact_table_grouped(p, fields, variant, dnp, group)?;
    if header.len() > 702 || rows.len() > 65_536 {
        return Err("the bill of materials workbook exceeds the sheet limits".into());
    }
    let prolog = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";
    let mut sheet = String::new();
    sheet.push_str(prolog);
    sheet.push_str("<worksheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><sheetData>");
    sheet.push_str("<row r=\"1\">");
    for (i, cell) in header.iter().enumerate() {
        sheet.push_str(&format!(
            "<c r=\"{}1\" s=\"1\" t=\"inlineStr\"><is><t>{}</t></is></c>",
            xlsx_column(i),
            xlsx_escape(cell)
        ));
    }
    sheet.push_str("</row>");
    for (r, row) in rows.iter().enumerate() {
        let row_num = r + 2;
        sheet.push_str(&format!("<row r=\"{}\">", row_num));
        for (i, cell) in row.iter().enumerate() {
            sheet.push_str(&format!(
                "<c r=\"{}{}\" t=\"inlineStr\"><is><t>{}</t></is></c>",
                xlsx_column(i),
                row_num,
                xlsx_escape(cell)
            ));
        }
        sheet.push_str("</row>");
    }
    sheet.push_str("</sheetData></worksheet>");
    let content_types = format!(
        "{}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/xl/workbook.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml\"/><Override PartName=\"/xl/worksheets/sheet1.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml\"/><Override PartName=\"/xl/styles.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml\"/></Types>",
        prolog
    );
    let rels = format!(
        "{}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"xl/workbook.xml\"/></Relationships>",
        prolog
    );
    let workbook = format!(
        "{}<workbook xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\"><sheets><sheet name=\"Bill of Materials\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>",
        prolog
    );
    let workbook_rels = format!(
        "{}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet\" Target=\"worksheets/sheet1.xml\"/><Relationship Id=\"rId2\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles\" Target=\"styles.xml\"/></Relationships>",
        prolog
    );
    let styles = format!(
        "{}<styleSheet xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><fonts count=\"2\"><font><sz val=\"11\"/><name val=\"Calibri\"/></font><font><b/><sz val=\"11\"/><name val=\"Calibri\"/></font></fonts><fills count=\"2\"><fill><patternFill patternType=\"none\"/></fill><fill><patternFill patternType=\"gray125\"/></fill></fills><borders count=\"1\"><border/></borders><cellStyleXfs count=\"1\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\"/></cellStyleXfs><cellXfs count=\"2\"><xf numFmtId=\"0\" fontId=\"0\" fillId=\"0\" borderId=\"0\" xfId=\"0\"/><xf numFmtId=\"0\" fontId=\"1\" fillId=\"0\" borderId=\"0\" xfId=\"0\" applyFont=\"1\"/></cellXfs></styleSheet>",
        prolog
    );
    let entries = vec![
        (
            "[Content_Types].xml".to_string(),
            content_types.into_bytes(),
        ),
        ("_rels/.rels".to_string(), rels.into_bytes()),
        ("xl/workbook.xml".to_string(), workbook.into_bytes()),
        (
            "xl/_rels/workbook.xml.rels".to_string(),
            workbook_rels.into_bytes(),
        ),
        ("xl/styles.xml".to_string(), styles.into_bytes()),
        ("xl/worksheets/sheet1.xml".to_string(), sheet.into_bytes()),
    ];
    crate::zip_entries(&entries)
}

fn xlsx_column(index: usize) -> String {
    let mut result = Vec::new();
    let mut n = index;
    loop {
        let digit = n % 26;
        result.push(b'A' + digit as u8);
        n /= 26;
        if n == 0 {
            break;
        }
        n -= 1;
    }
    result.reverse();
    String::from_utf8(result).unwrap_or_default()
}

fn xlsx_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn resolve_bom_variant<'a>(
    p: &'a Project,
    variant: Option<&str>,
) -> Result<Option<&'a pcbcraft_doc::Variant>, String> {
    match variant.map(str::trim) {
        None | Some("") => Ok(None),
        Some(name) => Ok(Some(
            p.variants
                .iter()
                .find(|v| v.name == name)
                .ok_or_else(|| format!("no variant named {name}"))?,
        )),
    }
}
fn bom_field_columns(p: &Project, fields: &[String]) -> Result<Vec<(String, String)>, String> {
    if fields.len() > 16 {
        return Err("a bill of materials lists at most 16 properties".into());
    }
    for key in fields {
        if key.is_empty() || key.len() > 64 {
            return Err("property names must be 1 to 64 bytes".into());
        }
    }
    Ok(if fields.is_empty() {
        p.bom_fields
            .iter()
            .map(|f| {
                (
                    f.key.clone(),
                    if f.label.is_empty() {
                        f.key.clone()
                    } else {
                        f.label.clone()
                    },
                )
            })
            .collect()
    } else {
        fields
            .iter()
            .map(|key| (key.clone(), key.clone()))
            .collect()
    })
}
fn component_footprint_export(
    c: &pcbcraft_doc::Component,
    variant: Option<&pcbcraft_doc::Variant>,
) -> String {
    match variant.and_then(|v| v.footprints.iter().find(|o| o.component == c.id)) {
        Some(swap) => swap.footprint.clone(),
        None => match &c.library_footprint {
            Some(footprint) => format!("{}:{}", footprint.library, footprint.definition.name),
            None => "starter pads".into(),
        },
    }
}
/// Parts table CSV with one row per component sorted by reference, or grouped like
/// [`bom_csv`]. Variant DNP skips match the bill of materials export.
pub fn parts_table_csv(
    p: &Project,
    fields: &[String],
    variant: Option<&str>,
    grouped: bool,
) -> Result<String, String> {
    if grouped {
        return bom_csv(p, fields, variant);
    }
    p.validate()?;
    let variant = resolve_bom_variant(p, variant)?;
    let columns = bom_field_columns(p, fields)?;
    let mut rows: Vec<(&pcbcraft_doc::Component, String)> = Vec::new();
    for c in &p.components {
        if c.is_bare_pad() || variant.is_some_and(|v| v.dnp.contains(&c.id)) {
            continue;
        }
        rows.push((c, component_footprint_export(c, variant)));
    }
    rows.sort_by(|a, b| a.0.reference.cmp(&b.0.reference));
    let mut out = String::from("reference,value,footprint");
    for (_, header) in &columns {
        out.push(',');
        out.push_str(&csv_cell(header));
    }
    out.push('\n');
    for (c, footprint) in rows {
        out.push_str(&csv_cell(&c.reference));
        out.push(',');
        out.push_str(&csv_cell(&c.value));
        out.push(',');
        out.push_str(&csv_cell(&footprint));
        for (key, _) in &columns {
            out.push(',');
            out.push_str(&csv_cell(&c.bom_value(key)));
        }
        out.push('\n');
    }
    Ok(out)
}
/// Layout parts table CSV: one row per placed footprint with side, rotation, lock and position.
pub fn parts_table_csv_layout(p: &Project, variant: Option<&str>) -> Result<String, String> {
    p.validate()?;
    const MAX_PLACED: usize = 5_000;
    if p.board.footprints.len() > MAX_PLACED {
        return Err("parts table exceeds the placed-object limit".into());
    }
    let variant = resolve_bom_variant(p, variant)?;
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mut rows: Vec<(String, String)> = Vec::new();
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        if c.is_bare_pad() || variant.is_some_and(|v| v.dnp.contains(&c.id)) {
            continue;
        }
        let package = match &c.library_footprint {
            Some(footprint) => footprint.definition.name.clone(),
            None => c.kind.clone(),
        };
        let side = if f.board_side() == pcbcraft_doc::Layer::Back {
            "back"
        } else {
            "front"
        };
        let locked = if f.locked.unwrap_or(false) {
            "true"
        } else {
            "false"
        };
        let line = format!(
            "{},{},{},{},{:.3},{},{:.3},{:.3}",
            csv_cell(&c.reference),
            csv_cell(&c.value),
            csv_cell(&package),
            side,
            f.rotation.rem_euclid(360.0),
            locked,
            f.position.x,
            f.position.y
        );
        rows.push((c.reference.clone(), line));
    }
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    let mut out = String::from("reference,value,package,side,rotation,locked,x_mm,y_mm\n");
    for (_, line) in rows {
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}
/// Quote a CSV cell only when it needs it: commas, quotes or newlines.
fn csv_cell(text: &str) -> String {
    if text.contains([',', '"', '\n']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}
/// Plain-text netlist: one line per connected net, listing the component
/// pins it carries as `REFERENCE.PIN`, sorted by net name and reference.
#[allow(dead_code)]
fn xml_escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

pub use ipc2581_export::ipc2581_text;

/// Parse a footprint assignment text: one pair per line, a component reference
/// first and the footprint file after whitespace; blank lines and # comments are
/// ignored, matching the files footprint assignment exports produce.
pub fn read_fp_assignments(text: &str) -> Result<Vec<(String, String)>, String> {
    const MAX_ROWS: usize = 64;
    let mut rows = Vec::new();
    for (number, line) in text.lines().enumerate() {
        let line = line.trim_end();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((reference, path)) = line.split_once([' ', '\t']) else {
            return Err(format!(
                "line {} needs a reference and a footprint path",
                number + 1
            ));
        };
        let reference = reference.trim();
        let path = path.trim();
        if reference.is_empty() || reference.len() > 64 || reference.contains(['*', '?']) {
            return Err(format!(
                "line {} has a reference outside 1 to 64 plain bytes",
                number + 1
            ));
        }
        if path.is_empty() || path.len() > 1024 {
            return Err(format!(
                "line {} has a path outside 1 to 1024 bytes",
                number + 1
            ));
        }
        rows.push((reference.to_string(), path.to_string()));
        if rows.len() > MAX_ROWS {
            return Err("an assignment file may hold up to 64 rows".into());
        }
    }
    if rows.is_empty() {
        return Err("an assignment file needs at least one row".into());
    }
    Ok(rows)
}

/// Export the board as a simple ASCII netlist: component pin connections
/// grouped by reference, with net names resolved.
pub fn netlist_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_PINS: usize = 50_000;
    let names: std::collections::BTreeMap<u64, String> =
        p.nets.iter().map(|n| (n.id, n.name.clone())).collect();
    let mut rows: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pins = 0usize;
    for c in &p.components {
        for pin in &c.pins {
            let Some(net) = pin.net else {
                continue;
            };
            pins += 1;
            if pins > MAX_PINS {
                return Err("netlist exceeds the pin limit".into());
            }
            let name = names
                .get(&net)
                .ok_or("pin references an unknown net")?
                .clone();
            rows.entry(name)
                .or_default()
                .push(format!("{}.{}", c.reference, pin.number));
        }
    }
    let mut out = String::from("# PCBCraft netlist\n");
    out.push_str(&format!(
        "# board: {} x {} mm\n# nets: {}\n",
        p.board.width,
        p.board.height,
        rows.len()
    ));
    for (name, list) in &mut rows {
        list.sort();
        out.push_str(name);
        for entry in list {
            out.push(' ');
            out.push_str(entry);
        }
        out.push('\n');
    }
    Ok(out)
}
/// Plain-text design report: a board summary, one row per component with
/// its package and placement, one row per net listing every pin that sits on
/// it, and a manufacturability block from `manufacturability_lines`.
pub fn report_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_PINS: usize = 50_000;
    const MAX_ROWS: usize = 20_000;
    let names: BTreeMap<u64, String> = p.nets.iter().map(|n| (n.id, n.name.clone())).collect();
    let mut rows: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pins = 0usize;
    for c in &p.components {
        for pin in &c.pins {
            let Some(net) = pin.net else {
                continue;
            };
            pins += 1;
            if pins > MAX_PINS {
                return Err("report exceeds the pin limit".into());
            }
            let name = names
                .get(&net)
                .ok_or("pin references an unknown net")?
                .clone();
            rows.entry(name)
                .or_default()
                .push(format!("{}.{}", c.reference, pin.number));
        }
    }
    if p.components.len() + rows.len() > MAX_ROWS {
        return Err("report exceeds the row limit".into());
    }
    let title = p.name.trim();
    let mut out = format!(
        "Design report for {}\n",
        if title.is_empty() {
            "untitled board"
        } else {
            title
        }
    );
    out.push_str(&format!(
        "Board: {:.3} x {:.3} mm, thickness {:.3} mm, clearance {:.3} mm, finish {}\n",
        p.board.width, p.board.height, p.board.thickness, p.board.clearance, p.board.finish
    ));
    out.push_str(&format!(
        "Counts: {} components, {} nets, {} tracks, {} vias, {} zones, {} holes\n\n",
        p.components.len(),
        p.nets.len(),
        p.board.tracks.len(),
        p.board.vias.len(),
        p.board.zones.len(),
        p.board.holes.len()
    ));
    out.push_str("COMPONENTS\nREF,VALUE,PACKAGE,X,Y,ROTATION\n");
    let mut refs: Vec<&pcbcraft_doc::Component> = p.components.iter().collect();
    refs.sort_by(|a, b| a.reference.cmp(&b.reference));
    for c in refs {
        let package = c
            .library_footprint
            .as_ref()
            .map(|f| f.definition.name.as_str())
            .unwrap_or("-");
        out.push_str(&format!(
            "{},{},{},{:.3},{:.3},{:.1}\n",
            c.reference,
            if c.value.is_empty() { "-" } else { &c.value },
            package,
            c.position.x,
            c.position.y,
            c.rotation.rem_euclid(360.0)
        ));
    }
    out.push_str("\nNETS\nNET,PINS\n");
    for (name, list) in &rows {
        let mut list = list.clone();
        list.sort();
        out.push_str(&format!("{},\"{}\"\n", name, list.join(" ")));
    }
    out.push_str("\nMANUFACTURABILITY\n");
    for line in manufacturability_lines(p) {
        out.push_str(&line);
        out.push('\n');
    }
    Ok(out)
}

/// The manufacturability block of the design report, one plain line per fact.
///
/// With fabrication rules it names the preset and its limits, and adds the
/// smallest ring and track. Without rules it states only board size, hole
/// counts and the smallest drill. No metric that needs a limit is guessed.
///
/// # Rules
/// Reads document data only; `pcbcraft-rules` is not a dependency here.
///
/// # Dependencies
/// `FabRules` in `crates/doc/src/fab.rs`, `Pad::drill_capsule` and
/// `Pad::min_annular_ring` in `crates/doc/src/lib.rs`.
///
/// # Do not
/// Do not print a limit the board does not record.
pub fn manufacturability_lines(p: &Project) -> Vec<String> {
    let rules = p.board.rules.as_ref();
    let allowance = rules.and_then(|r| r.plating_allowance).unwrap_or(0.0);
    let mut plated = 0usize;
    let mut unplated = 0usize;
    let mut slots = 0usize;
    let mut smallest: Option<f64> = None;
    let mut note = |d: f64| smallest = Some(smallest.map_or(d, |s| s.min(d)));
    let mut via_ring: Option<f64> = None;
    for v in p.board.vias.iter().filter(|v| v.drill > 0.0) {
        plated += 1;
        note(v.drill);
        let ring = (v.diameter - (v.drill + allowance)) / 2.0;
        via_ring = Some(via_ring.map_or(ring, |r: f64| r.min(ring)));
    }
    for h in &p.board.holes {
        unplated += 1;
        slots += usize::from(h.is_slot());
        note(h.diameter);
    }
    let mut pad_ring: Option<f64> = None;
    for pad in p.board.footprints.iter().flat_map(|f| &f.pads) {
        let Some(d) = pad.drill_capsule() else {
            continue;
        };
        if d.plated {
            plated += 1;
        } else {
            unplated += 1;
        }
        slots += usize::from(d.start.distance(d.end) > 1e-9);
        note(d.radius * 2.0);
        if let Some(ring) = pad.min_annular_ring(allowance) {
            pad_ring = Some(pad_ring.map_or(ring, |r: f64| r.min(ring)));
        }
    }
    let blind_buried_count = p
        .board
        .vias
        .iter()
        .filter(|v| fab_export::partial_via_span(p, v).is_some())
        .count();
    let mut lines = vec![
        format!(
            "Board size: {:.3} x {:.3} mm",
            p.board.width, p.board.height
        ),
        format!("Copper layers: {}", p.copper_layer_count()),
        format!("Board thickness: {:.3} mm", p.board.thickness),
        format!(
            "Surface finish: {}",
            if p.board.finish.is_empty() {
                "none recorded"
            } else {
                &p.board.finish
            }
        ),
        format!(
            "Blind or buried vias: {}",
            if blind_buried_count > 0 {
                blind_buried_count.to_string()
            } else {
                "none".to_string()
            }
        ),
        format!("Holes: {plated} plated, {unplated} unplated, {slots} slots"),
    ];
    match smallest {
        Some(d) => lines.push(format!("Smallest finished drill: {d:.3} mm")),
        None => lines.push("Smallest finished drill: no holes".into()),
    }
    let Some(rules) = rules else {
        lines.push("Fabrication limits: none recorded for this board".into());
        return lines;
    };
    if let Some(name) = &rules.preset {
        lines.push(format!("Fabrication preset: {name}"));
    }
    if let Some(url) = &rules.source_url {
        lines.push(format!("Limits source: {url}"));
    }
    if let Some(date) = &rules.retrieved {
        lines.push(format!("Limits retrieved: {date}"));
    }
    let ring = |label: &str, value: Option<f64>| match value {
        Some(r) => format!("{label}: {r:.3} mm"),
        None => format!("{label}: none on this board"),
    };
    lines.push(ring("Smallest via annular ring", via_ring));
    lines.push(ring("Smallest plated pad annular ring", pad_ring));
    let track = p.board.tracks.iter().map(|t| t.width).reduce(f64::min);
    lines.push(match track {
        Some(w) => format!("Smallest track width: {w:.3} mm"),
        None => "Smallest track width: no tracks".into(),
    });
    lines
}
/// Netlist as a HyperLynx-style simulation netlist CSV: one line per net,
/// the net name followed by every `reference.pin` that sits on it, comma
/// Drill tool chart as CSV: one row per distinct drill diameter and slot
/// span listing plating and hit count, with a total row and the recorded
/// drill tolerance, so a drill press operator can pick tools at a glance.
pub fn drill_chart_csv(p: &Project) -> Result<String, String> {
    p.validate()?;
    let tools = fab_export::drill_tool_counts(p)?;
    let total: usize = tools.values().sum();
    let title = if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    };
    let mut out = format!("# Drill tool chart for {title}\n");
    if let Some(t) = p.board.machining.as_ref().and_then(|m| m.drill_tolerance) {
        out.push_str(&format!("# Drill tolerance +/-{t:.3} mm\n"));
    }
    out.push_str("TOOL,DIAMETER_MM,SLOT_MM,PLATED,HOLES\n");
    for (n, ((d, span, plated), hits)) in tools.iter().enumerate() {
        out.push_str(&format!(
            "T{},{:.3},{:.3},{},{}\n",
            n + 1,
            *d as f64 / 1_000.0,
            *span as f64 / 1_000.0,
            if *plated { "yes" } else { "no" },
            hits,
        ));
    }
    out.push_str(&format!("TOTAL,,,,{total}\n"));
    Ok(out)
}

/// Board statistics as CSV: one `KEY,VALUE` row per counter covering the
/// outline, parts, nets, pins, routing, vias, zones and documentation items,
/// so a design summary for quotes or reviews regenerates from the project.
pub fn stats_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    let title = if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    };
    let mut pins = 0usize;
    let mut connected = 0usize;
    let mut library_footprints = 0usize;
    for c in &p.components {
        if c.library_footprint.is_some() {
            library_footprints += 1;
        }
        for pin in &c.pins {
            pins += 1;
            if pin.net.is_some() {
                connected += 1;
            }
        }
    }
    let mut track_length = 0.0;
    let mut arced = 0usize;
    for t in &p.board.tracks {
        track_length += (t.end.x - t.start.x).hypot(t.end.y - t.start.y);
        if t.arc.is_some() {
            arced += 1;
        }
    }
    let mut drills = 0usize;
    for v in &p.board.vias {
        if v.drill > 0.0 {
            drills += 1;
        }
    }
    for f in &p.board.footprints {
        for pad in &f.pads {
            if pad.geometry.as_ref().is_some_and(|g| g.drill.is_some()) {
                drills += 1;
            }
        }
    }
    let rows: [(&str, String); 19] = [
        ("board_width_mm", format!("{:.3}", p.board.width)),
        ("board_height_mm", format!("{:.3}", p.board.height)),
        ("board_thickness_mm", format!("{:.3}", p.board.thickness)),
        ("components", p.components.len().to_string()),
        ("library_footprints", library_footprints.to_string()),
        ("nets", p.nets.len().to_string()),
        ("pins", pins.to_string()),
        ("pins_connected_to_nets", connected.to_string()),
        ("pins_without_net", (pins - connected).to_string()),
        ("track_segments", p.board.tracks.len().to_string()),
        ("track_arcs", arced.to_string()),
        ("track_length_mm", format!("{:.1}", track_length)),
        ("vias", p.board.vias.len().to_string()),
        ("drilled_holes_total", drills.to_string()),
        ("copper_zones", p.board.zones.len().to_string()),
        ("copper_cutouts", p.board.cutouts.len().to_string()),
        ("fiducials", p.board.fiducials.len().to_string()),
        ("board_texts", p.board.texts.len().to_string()),
        ("graphics", p.graphics.len().to_string()),
    ];
    let mut out = format!("# Board statistics for {title}\nKEY,VALUE\n");
    for (key, value) in rows {
        out.push_str(&format!("{key},{value}\n"));
    }
    Ok(out)
}

/// Board stackup report as plain text: board size, substrate and finish
/// data, every recorded layer note with its role and thickness, and any
/// machining tolerances, as one fabrication summary sheet.
pub fn stackup_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    let title = if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    };
    let mut out = format!(
        "Stackup report for {title}\n\
         Board: {:.3} x {:.3} x {:.3} mm\n\
         Substrate permittivity: {:.2}\n\
         Surface finish: {}\n\
         Drill origin: {:.3}, {:.3} mm\n\n\
         Layer notes:\nNAME,KIND,THICKNESS_MM,ON_COPPER\n",
        p.board.width,
        p.board.height,
        p.board.thickness,
        p.board.er,
        p.board.finish,
        p.board.drill_origin.x,
        p.board.drill_origin.y
    );
    if p.board.layer_records.is_empty() {
        out.push_str("(none recorded)\n");
    }
    let mut total = 0.0;
    for l in &p.board.layer_records {
        // Coatings, masks, paste and silk name the copper row they sit on.
        let on_copper = if matches!(
            l.kind.as_str(),
            "soldermask"
                | "silkscreen"
                | "paste"
                | "coverlay"
                | "peelable_mask"
                | "carbon_ink"
                | "gold_mask"
                | "heatsink_mask"
                | "silver_mask"
                | "tin_mask"
        ) {
            p.linked_copper(&l.name).unwrap_or_default()
        } else {
            String::new()
        };
        out.push_str(&format!(
            "{},{},{:.3},{on_copper}\n",
            l.name, l.kind, l.thickness
        ));
        total += l.thickness;
    }
    out.push_str(&format!("Total recorded thickness: {:.3} mm\n", total));
    let roles: Vec<_> = p
        .copper_layers()
        .into_iter()
        .filter_map(|layer| {
            p.copper_layer_plane_role(layer)
                .map(|role| (p.layer_name(layer), role))
        })
        .collect();
    if !roles.is_empty() {
        out.push_str("\nInner copper plane roles:\nLAYER,ROLE\n");
        for (name, role) in roles {
            out.push_str(&format!("{name},{role}\n"));
        }
    }
    if !p.board.layer_records.is_empty() {
        out.push_str("\nCopper layers for fabrication:\nPOSITION,LABEL,NAME,GERBER_FUNCTION\n");
        for layer in p.copper_layers() {
            let position = layer.index() as u32 + 1;
            let label = fab_layers::copper_fabrication_label(p, layer);
            let name = p.layer_name(layer);
            let function = fab_layers::copper_gerber_file_function(p, layer);
            out.push_str(&format!(
                "{position},{label},{name},{}\n",
                csv_cell(&function)
            ));
        }
    }
    if let Some(m) = &p.board.machining {
        out.push_str("\nMachining notes:\n");
        if let Some(v) = m.edge_plating {
            out.push_str(&format!("Edge plating: {}\n", if v { "yes" } else { "no" }));
        }
        if let Some(v) = m.drill_tolerance {
            out.push_str(&format!("Drill tolerance: +/- {:.3} mm\n", v));
        }
        if let Some(v) = m.edge_tolerance {
            out.push_str(&format!("Edge tolerance: +/- {:.3} mm\n", v));
        }
    }
    Ok(out)
}

/// Export the board as a HyperLynx-style simulation netlist CSV, with pins
/// separated by commas, nets sorted by name and pins sorted by reference and
/// number.
pub fn hyperlynx_csv(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_PINS: usize = 50_000;
    let names: BTreeMap<u64, String> = p.nets.iter().map(|n| (n.id, n.name.clone())).collect();
    let mut rows: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pins = 0usize;
    for c in &p.components {
        for pin in &c.pins {
            let Some(net) = pin.net else {
                continue;
            };
            pins += 1;
            if pins > MAX_PINS {
                return Err("netlist exceeds the pin limit".into());
            }
            let name = names
                .get(&net)
                .ok_or("pin references an unknown net")?
                .clone();
            rows.entry(name)
                .or_default()
                .push(format!("{}.{}", c.reference, pin.number));
        }
    }
    if rows.is_empty() {
        return Err("design has no connected nets to export".into());
    }
    let mut out = String::new();
    for (name, mut list) in rows {
        list.sort();
        out.push_str(&name);
        for entry in list {
            out.push(',');
            out.push_str(&entry);
        }
        out.push('\n');
    }
    if p.copper_layer_count() > 2 {
        let mut layer_nets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for track in &p.board.tracks {
            let net = names
                .get(&track.net)
                .ok_or("track references an unknown net")?
                .clone();
            layer_nets
                .entry(p.layer_name(track.layer))
                .or_default()
                .insert(net);
        }
        for zone in &p.board.zones {
            if !zone.filled {
                continue;
            }
            let net = names
                .get(&zone.net)
                .ok_or("zone references an unknown net")?
                .clone();
            layer_nets
                .entry(p.layer_name(zone.layer))
                .or_default()
                .insert(net);
        }
        let bottom = p.copper_layer_count().saturating_sub(1);
        for layer in p.copper_layers() {
            let idx = layer.index();
            if idx == 0 || idx == bottom {
                continue;
            }
            let lname = p.layer_name(layer);
            let Some(nets) = layer_nets.get(&lname) else {
                continue;
            };
            if nets.is_empty() {
                continue;
            }
            out.push_str(&format!("# layer {lname}\n"));
            for net in nets {
                out.push_str(net);
                out.push('\n');
            }
        }
    }
    Ok(out)
}
/// In-circuit test netlist in IPC-D-356A style fixed columns: five-digit net
/// number, twelve-column component reference, ten-column pin name, a 000000
/// operation code and eight-digit X and Y coordinates in micrometres, sorted
/// by net number, then reference, then pin. Comment lines start with `*`.
pub fn ipc356_netlist(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_PINS: usize = 50_000;
    let numbers: BTreeMap<u64, usize> = p
        .nets
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i + 1))
        .collect();
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mut rows: Vec<(usize, String, String, i64, i64)> = Vec::new();
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        if c.reference.len() > 12 {
            return Err("reference is too long for the test netlist".into());
        }
        for pad in &f.pads {
            if pad.number.len() > 10 {
                return Err("pin name is too long for the test netlist".into());
            }
            let net = match pad.net {
                Some(n) => *numbers.get(&n).ok_or("pad references an unknown net")?,
                None => 0,
            };
            let world = f.place(pad.offset);
            if !world.x.is_finite() || !world.y.is_finite() {
                return Err("pad position is not a number".into());
            }
            let (x, y) = (
                (world.x * 1000.0).round() as i64,
                (world.y * 1000.0).round() as i64,
            );
            if x < 0 || y < 0 || x > 99_999_999 || y > 99_999_999 {
                return Err("pad coordinates fall outside the test file range".into());
            }
            rows.push((net, c.reference.clone(), pad.number.clone(), x, y));
        }
    }
    if rows.len() > MAX_PINS {
        return Err("test netlist exceeds the pin limit".into());
    }
    rows.sort();
    let mut out = format!(
        "*- PCBCraft IPC-D-356A test netlist\n*- board {} x {} mm, {} nets\n",
        p.board.width,
        p.board.height,
        p.nets.len()
    );
    for (net, reference, pin, x, y) in &rows {
        out.push_str(&format!(
            "{net:05}{reference:<12}{pin:<10}000000{x:08}{y:08}\n"
        ));
    }
    Ok(out)
}

fn component_is_test_point(c: &pcbcraft_doc::Component) -> bool {
    if let Some(sym) = &c.library_symbol {
        if sym
            .definition
            .description
            .eq_ignore_ascii_case("test point")
        {
            return true;
        }
        if sym.definition.reference == "TP" {
            return true;
        }
    }
    if let Some(fp) = &c.library_footprint {
        let name = fp.definition.name.as_str();
        if name.starts_with("Test_") || name.contains("TestPoint") {
            return true;
        }
    }
    false
}

fn pad_size_mm(pad: &pcbcraft_doc::Pad) -> f64 {
    if let Some(g) = &pad.geometry {
        g.size.x.max(g.size.y).max(pad.diameter)
    } else {
        pad.diameter
    }
}

/// Test-point CSV for fixture builders: one row per pad on a test-point
/// footprint with net name, reference designator, centre coordinates, copper
/// side and pad size. Comment lines state millimetre units and the side
/// vocabulary; write it beside the IPC-D-356 netlist from the same export job.
pub fn testpoints_csv(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_POINTS: usize = 5_000;
    let names: BTreeMap<u64, String> = p.nets.iter().map(|n| (n.id, n.name.clone())).collect();
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let title = if p.name.trim().is_empty() {
        "untitled board"
    } else {
        p.name.trim()
    };
    let mut rows: Vec<(String, String, f64, f64, &'static str, f64)> = Vec::new();
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        if !component_is_test_point(c) {
            continue;
        }
        let back = f.board_side() == pcbcraft_doc::Layer::Back;
        let side = if back { "bottom" } else { "top" };
        for pad in &f.pads {
            let world = f.place(pad.offset);
            if !world.x.is_finite() || !world.y.is_finite() {
                return Err("pad position is not a number".into());
            }
            let net = pad
                .net
                .and_then(|id| names.get(&id).cloned())
                .unwrap_or_default();
            let size = pad_size_mm(pad);
            if size <= 0.0 || !size.is_finite() {
                return Err("test pad size is not a positive number".into());
            }
            rows.push((net, c.reference.clone(), world.x, world.y, side, size));
        }
    }
    if rows.len() > MAX_POINTS {
        return Err("test-point list exceeds the pad limit".into());
    }
    rows.sort_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)));
    let mut out = format!("# Test points for {title}\n");
    out.push_str("# Coordinates and pad size in millimetres\n");
    out.push_str("# Side column: top or bottom (front or back copper)\n");
    out.push_str("NET,DESIGNATOR,X_MM,Y_MM,SIDE,PAD_SIZE_MM\n");
    for (net, designator, x, y, side, size) in rows {
        out.push_str(&format!(
            "{},{},{:.3},{:.3},{},{:.3}\n",
            csv_cell(&net),
            csv_cell(&designator),
            x,
            y,
            side,
            size
        ));
    }
    Ok(out)
}

/// Pick-and-place placement file: one row per placed footprint in the classic
/// centroid format (`SMT|THT,reference,X,Y,rotation,side,package`), sorted by
/// reference. Side comes from the pad layers; height is unknown to this tool.
pub fn placement_text(p: &Project) -> Result<String, String> {
    placement_text_with_profile(p, None)
}
/// Fabrication plot report as CSV: one row per copper layer counting the
/// elements a plot of that layer would draw (pads, tracks, vias, zones,
/// text, fiducials and holes) with the bounding box of that layer's
/// elements in millimetres, plus a totals row. Through-hole elements are
/// listed on both copper layers, as both would be plotted.
pub fn plot_csv(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_ELEMENTS: usize = 50_000;
    #[derive(Default)]
    struct LayerPlot {
        pads: usize,
        tracks: usize,
        vias: usize,
        zones: usize,
        texts: usize,
        fiducials: usize,
        holes: usize,
        min: Option<(f64, f64)>,
        max: Option<(f64, f64)>,
    }
    let mut layers: BTreeMap<&str, LayerPlot> = BTreeMap::new();
    layers.insert("F.Cu", LayerPlot::default());
    layers.insert("B.Cu", LayerPlot::default());
    let mut elements = 0usize;
    let mut touch = |layers: &mut BTreeMap<&str, LayerPlot>,
                     layer: &str,
                     seen: &mut dyn FnMut(&mut LayerPlot),
                     points: &[(f64, f64)]|
     -> Result<(), String> {
        elements += 1;
        if elements > MAX_ELEMENTS {
            return Err("board exceeds the plot element limit".into());
        }
        let plot = layers
            .get_mut(layer)
            .ok_or_else(|| format!("unknown layer {layer}"))?;
        seen(plot);
        for &(x, y) in points {
            plot.min = Some(match plot.min {
                Some((mx, my)) => (mx.min(x), my.min(y)),
                None => (x, y),
            });
            plot.max = Some(match plot.max {
                Some((mx, my)) => (mx.max(x), my.max(y)),
                None => (x, y),
            });
        }
        Ok(())
    };
    for f in &p.board.footprints {
        for pad in &f.pads {
            let Some(geometry) = &pad.geometry else {
                continue;
            };
            let centre = f.place(geometry.position);
            let points = [(centre.x, centre.y)];
            for layer in f.pad_geometry_layers(pad) {
                let name = match layer.as_str() {
                    "F.Cu" | "B.Cu" => Some(layer.as_str()),
                    "*.Cu" => None,
                    _ => continue,
                };
                match name {
                    Some(name) => touch(&mut layers, name, &mut |plot| plot.pads += 1, &points)?,
                    None => {
                        for name in ["F.Cu", "B.Cu"] {
                            touch(&mut layers, name, &mut |plot| plot.pads += 1, &points)?
                        }
                    }
                }
            }
        }
    }
    for track in &p.board.tracks {
        let points = [(track.start.x, track.start.y), (track.end.x, track.end.y)];
        touch(
            &mut layers,
            &p.layer_name(track.layer),
            &mut |plot| plot.tracks += 1,
            &points,
        )?;
    }
    for via in &p.board.vias {
        let points = [(via.position.x, via.position.y)];
        for name in ["F.Cu", "B.Cu"] {
            touch(&mut layers, name, &mut |plot| plot.vias += 1, &points)?;
        }
    }
    for zone in &p.board.zones {
        let points: Vec<(f64, f64)> = zone.outline.iter().map(|pt| (pt.x, pt.y)).collect();
        touch(
            &mut layers,
            &p.layer_name(zone.layer),
            &mut |plot| plot.zones += 1,
            &points,
        )?;
    }
    for text in &p.board.texts {
        let points = [(text.position.x, text.position.y)];
        touch(
            &mut layers,
            &p.layer_name(text.layer),
            &mut |plot| plot.texts += 1,
            &points,
        )?;
    }
    for fiducial in &p.board.fiducials {
        let points = [(fiducial.position.x, fiducial.position.y)];
        touch(
            &mut layers,
            &p.layer_name(fiducial.layer),
            &mut |plot| plot.fiducials += 1,
            &points,
        )?;
    }
    for hole in &p.board.holes {
        let points = [
            (hole.start().x, hole.start().y),
            (hole.finish().x, hole.finish().y),
        ];
        for name in ["F.Cu", "B.Cu"] {
            touch(&mut layers, name, &mut |plot| plot.holes += 1, &points)?;
        }
    }
    let coord = |v: Option<(f64, f64)>, first: bool| -> String {
        match v {
            Some((x, y)) => format!("{:.3}", if first { x } else { y }),
            None => String::new(),
        }
    };
    let mut out =
        String::from("layer,pads,tracks,vias,zones,text,fiducials,holes,min_x,min_y,max_x,max_y\n");
    let mut totals = [0usize; 7];
    for (name, plot) in &layers {
        let counts = [
            plot.pads,
            plot.tracks,
            plot.vias,
            plot.zones,
            plot.texts,
            plot.fiducials,
            plot.holes,
        ];
        for (total, value) in totals.iter_mut().zip(counts) {
            *total += value;
        }
        let mut row = vec![name.to_string()];
        row.extend(counts.iter().map(|v| v.to_string()));
        row.push(coord(plot.min, true));
        row.push(coord(plot.min, false));
        row.push(coord(plot.max, true));
        row.push(coord(plot.max, false));
        out.push_str(&row.join(","));
        out.push('\n');
    }
    let mut row = vec!["total".to_string()];
    row.extend(totals.iter().map(|v| v.to_string()));
    row.extend(std::iter::repeat_n(String::new(), 4));
    out.push_str(&row.join(","));
    out.push('\n');
    Ok(out)
}
/// Board as a legacy trace file for legacy importers and viewers: every pad
/// with its absolute position in whole mils and a front or back layer code,
/// followed by every net with its member pads. Coordinates are whole mils.
pub fn cmp_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_LINES: usize = 50_000;
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mils = |v: f64| (v / 0.0254).round() as i64;
    let mut components: Vec<String> = Vec::new();
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        for pad in &f.pads {
            let back = f.board_side() == pcbcraft_doc::Layer::Back;
            let at = f.place(pad.offset);
            components.push(format!(
                "$CD {}\t{}\t{}\t{}\t{}\t{}\t0",
                c.reference,
                pad.number,
                mils(at.x),
                mils(at.y),
                if back { 1 } else { 0 },
                usize::from(pad.diameter.max(0.0) > 0.0)
            ));
        }
    }
    let mut nets: Vec<String> = Vec::new();
    for n in &p.nets {
        let mut members: BTreeSet<(u64, usize)> = BTreeSet::new();
        for f in &p.board.footprints {
            for (i, pad) in f.pads.iter().enumerate() {
                if pad.net == Some(n.id) {
                    members.insert((f.component, i + 1));
                }
            }
        }
        if members.is_empty() {
            continue;
        }
        let list = members
            .iter()
            .map(|(c, i)| format!("{}\t{}", c, i))
            .collect::<Vec<_>>()
            .join("\t");
        nets.push(format!("{}\t{}\t{}", n.name, members.len(), list));
    }
    if components.is_empty() && nets.is_empty() {
        return Err("board has no placed pads or connected nets to export".into());
    }
    if components.len() + nets.len() > MAX_LINES {
        return Err("trace file exceeds the element limit".into());
    }
    Ok(format!(
        "$FILE\nTYPE:BOARD\nCODE:ASCII\n#\n{}\n$COMPONENTS\n{}\n$END\n#\n$NETS\n{}\n$END\n#\n$END\n",
        p.name,
        components.join("\n"),
        nets.join("\n")
    ))
}
/// Board as a GenCAD-style interchange text: tab-delimited component, pin and
/// net records with positions in whole mils. `%C` lines are one per placed
/// footprint in order, `%P` lines one per pad (shape, size and a front/back
/// layer), `%N` lines one per net that has placed pads, naming its members as
/// component and pad indexes.
pub fn gencad_text(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_RECORDS: usize = 50_000;
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mils = |v: f64| (v / 0.0254).round() as i64;
    let mut out = String::new();
    let mut records = 0usize;
    if p.copper_layer_count() > 2 {
        out.push_str(&format!("%H\t{}\n", p.copper_layer_count()));
        for layer in p.copper_layers() {
            out.push_str(&format!(
                "%L\t{}\t{}\n",
                layer.index() + 1,
                p.layer_name(layer)
            ));
        }
    }
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        records += 1;
        if records > MAX_RECORDS {
            return Err("interchange file exceeds the record limit".into());
        }
        out.push_str(&format!(
            "%C\t{}\t{}\t{}\t{}\t{}\t0\t0\t0\t0\n",
            c.reference,
            c.value,
            mils(f.position.x),
            mils(f.position.y),
            mils(f.rotation),
        ));
    }
    if p.board.footprints.is_empty() {
        return Err("board has no placed footprints to export".into());
    }
    for (ci, f) in p.board.footprints.iter().enumerate() {
        for pad in &f.pads {
            records += 1;
            if records > MAX_RECORDS {
                return Err("interchange file exceeds the record limit".into());
            }
            let at = f.place(pad.offset);
            let back = f.board_side() == pcbcraft_doc::Layer::Back;
            let shape = match pad
                .geometry
                .as_ref()
                .map(|g| (g.shape.as_str(), g.pad_type.as_str()))
            {
                Some(("circle", "thru_hole")) => "round",
                Some(("oval", _)) => "oval",
                _ => "rect",
            };
            out.push_str(&format!(
                "%P\t{}\t1\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                ci + 1,
                pad.number,
                mils(at.x),
                mils(at.y),
                shape,
                usize::from(pad.diameter.max(0.0) > 0.0),
                mils(pad.geometry.as_ref().map_or(pad.diameter, |g| g.size.x)),
                mils(pad.geometry.as_ref().map_or(pad.diameter, |g| g.size.y)),
                usize::from(back),
            ));
        }
    }
    for n in &p.nets {
        let mut members: BTreeSet<(usize, usize)> = BTreeSet::new();
        for (ci, f) in p.board.footprints.iter().enumerate() {
            for (pi, pad) in f.pads.iter().enumerate() {
                if pad.net == Some(n.id) {
                    members.insert((ci + 1, pi + 1));
                }
            }
        }
        if members.is_empty() {
            continue;
        }
        records += 1;
        if records > MAX_RECORDS {
            return Err("interchange file exceeds the record limit".into());
        }
        let list = members
            .iter()
            .flat_map(|(c, i)| [c.to_string(), i.to_string()])
            .collect::<Vec<_>>()
            .join("\t");
        out.push_str(&format!("%N\t{}\t{}\t{}\n", n.name, members.len(), list));
    }
    if p.copper_layer_count() > 2 {
        for track in &p.board.tracks {
            records += 1;
            if records > MAX_RECORDS {
                return Err("interchange file exceeds the record limit".into());
            }
            out.push_str(&format!(
                "%T\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                track.layer.index() + 1,
                p.net_name(track.net),
                mils(track.start.x),
                mils(track.start.y),
                mils(track.end.x),
                mils(track.end.y),
                mils(track.width),
            ));
        }
    }
    Ok(out)
}
pub use idf::{idf_board, idf_library};
/// Board as a Specctra-style board file for external autorouters: the board
/// boundary, layer stack with a through via type, net classes, every net with
/// its pins, component and pin placements, track wires (arcs sampled into
/// segments), vias, zone pours, rectangular rule areas as keepouts and the keepout
/// outlines that belong to placed parts.
/// Coordinates are whole micrometres at a resolution of 1000 per millimetre.
pub fn specctra_dsn(p: &Project) -> Result<String, String> {
    p.validate()?;
    const MAX_ELEMENTS: usize = 50_000;
    let mut count = 0usize;
    let bump = |n: &mut usize| -> Result<(), String> {
        *n += 1;
        if *n > MAX_ELEMENTS {
            return Err("board file exceeds the element limit".into());
        }
        Ok(())
    };
    let um = |v: f64| -> Result<i64, String> {
        let scaled = (v * 1000.0).round();
        if !scaled.is_finite() || scaled.abs() > 2_000_000_000.0 {
            return Err("board coordinate falls outside the file range".into());
        }
        Ok(scaled as i64)
    };
    let point =
        |q: &Point| -> Result<String, String> { Ok(format!("({} {})", um(q.x)?, um(q.y)?)) };
    let numbers: BTreeMap<u64, usize> = p
        .nets
        .iter()
        .enumerate()
        .map(|(i, n)| (n.id, i + 1))
        .collect();
    let net_number = |id: Option<u64>| -> Result<usize, String> {
        match id {
            None => Ok(0),
            Some(n) => numbers
                .get(&n)
                .copied()
                .ok_or_else(|| "element references an unknown net".to_string()),
        }
    };
    let refs: BTreeMap<u64, &pcbcraft_doc::Component> =
        p.components.iter().map(|c| (c.id, c)).collect();
    let mut out = format!(
        "(PCB {}\n  (resolution 1000.0 1000.0)\n  (units mm)\n",
        quote(&p.name)
    );
    out.push_str("  (network\n");
    for (i, net) in p.nets.iter().enumerate() {
        bump(&mut count)?;
        let mut pins: Vec<String> = Vec::new();
        for f in &p.board.footprints {
            let c = refs
                .get(&f.component)
                .ok_or("footprint references an unknown component")?;
            for (index, pad) in f.pads.iter().enumerate() {
                if pad.net == Some(net.id) {
                    pins.push(format!(
                        "{}.{}",
                        quote(&c.reference),
                        quote(&specctra_pin(f, index))
                    ));
                }
            }
        }
        out.push_str(&format!(
            "    (net {} {} (pins {}))\n",
            i + 1,
            quote(&net.name),
            pins.join(" ")
        ));
    }
    for class in &p.net_classes {
        bump(&mut count)?;
        out.push_str(&format!(
            "    (netclass {} (use {}))\n",
            quote(&class.name),
            quote(&class.name)
        ));
    }
    out.push_str("  )\n");
    for class in &p.net_classes {
        let mut line = format!(
            "  (classpath {} (circuit (minClearance {}) (sameNetClearance {}) (defaultTraceWidth {}))",
            quote(&class.name),
            um(class.clearance)?,
            um(class.clearance)?,
            um(class.width)?
        );
        for layer in p.copper_layers() {
            let name = quote(&p.layer_name(layer));
            line.push_str(&format!(" (layer {name} \"(c: {}))\")", um(class.width)?));
        }
        line.push('\n');
        out.push_str(&line);
    }
    let clearance = um(p.board.clearance)?;
    out.push_str("  (structure\n");
    for layer in p.copper_layers() {
        let name = quote(&p.layer_name(layer));
        out.push_str(&format!(
            "    (layer \"signal\" {name} (circuit (minClearance {clearance}) (viaSize 600 600) (viaDepth 0 0)))\n"
        ));
    }
    out.push_str(
        "    (layer \"through_via\" \"VIA\" (circuit (viaType \"VIA\")))\n    (layer \"boundary\" \"BOARD_BOUNDARY\" (boundary (direction \"positive\")))\n    (via \"VIA\" (type \"through_via\") (shape (circle (path (0 0)) (width 600))))\n  )\n",
    );
    out.push_str("  (image\n");
    let corners: Vec<Point> = board_edge_points(p)
        .iter()
        .map(|q| Point::new(q.0, q.1))
        .collect();
    let boundary: Result<Vec<String>, String> = corners.iter().map(point).collect();
    out.push_str(&format!(
        "    (polygon (layer BOARD_BOUNDARY) (net 0) (path {}))\n",
        boundary?.join(" ")
    ));
    for f in &p.board.footprints {
        let c = refs
            .get(&f.component)
            .ok_or("footprint references an unknown component")?;
        bump(&mut count)?;
        let side = if f.board_side() == pcbcraft_doc::Layer::Back {
            "bottom"
        } else {
            "top"
        };
        out.push_str(&format!(
            "    (component (name {}) (place (type fixed) (side {side}) (rotate {:.1}) (at {})))\n",
            quote(&c.reference),
            f.rotation.rem_euclid(360.0),
            point(&f.position)?
        ));
        for (index, pad) in f.pads.iter().enumerate() {
            bump(&mut count)?;
            let world = f.place(pad.offset);
            out.push_str(&format!(
                "    (pin (name {}.{}) (length 0) (at {}) (shape (circle (path (0 0)) (width {}))) (number {}))\n",
                quote(&c.reference),
                quote(&specctra_pin(f, index)),
                point(&world)?,
                um(pad.diameter.max(0.1))?,
                quote(&pad.number)
            ));
        }
    }
    for t in &p.board.tracks {
        bump(&mut count)?;
        let layer = specctra_layer_id(p, t.layer);
        let width = um(t.width)?;
        let net = net_number(Some(t.net))?;
        let segments: Vec<(Point, Point)> = match t.curve() {
            Some(arc) => {
                let steps = 8;
                let at = |i: usize| {
                    let a = arc.start_angle + arc.sweep * (i as f64 / steps as f64);
                    Point::new(
                        arc.center.x + arc.radius * a.cos(),
                        arc.center.y + arc.radius * a.sin(),
                    )
                };
                (0..steps).map(|i| (at(i), at(i + 1))).collect()
            }
            None => vec![(t.start, t.end)],
        };
        for (a, b) in segments {
            out.push_str(&format!(
                "    (wire (path (net {net}) (layer {layer}) (width {width}) {} {}))\n",
                point(&a)?,
                point(&b)?
            ));
        }
    }
    for v in &p.board.vias {
        bump(&mut count)?;
        let net = net_number(Some(v.net))?;
        out.push_str(&format!(
            "    (via (net {net}) (type VIA) (at {}))\n",
            point(&v.position)?
        ));
    }
    for z in &p.board.zones {
        bump(&mut count)?;
        let layer = specctra_layer_id(p, z.layer);
        let net = net_number(Some(z.net))?;
        let path: Result<Vec<String>, String> = z.outline.iter().map(point).collect();
        out.push_str(&format!(
            "    (polygon (layer {layer}) (net {net}) (path {}))\n",
            path?.join(" ")
        ));
    }
    // Areas that move with a part are outlines at any angle, in board space.
    for area in pcbcraft_doc::keepout_shapes(p) {
        if area.owner.is_none() {
            continue;
        }
        let kind = match (area.keepout.tracks, area.keepout.vias) {
            (true, true) => "keepout",
            (true, false) => "wire_keepout",
            (false, true) => "via_keepout",
            // The file has no word for an area that only stops pours or pads.
            (false, false) => continue,
        };
        let path: Result<Vec<String>, String> = area.outline.iter().map(point).collect();
        let path = path?.join(" ");
        for layer in &area.layers {
            bump(&mut count)?;
            out.push_str(&format!(
                "    ({kind} (layer {}) (net 0) (polygon {path}))\n",
                p.layer_name(*layer)
            ));
        }
    }
    for area in p
        .board
        .rule_areas
        .iter()
        .filter(|a| a.footprint_ref.is_none())
    {
        bump(&mut count)?;
        let layers: Vec<String> = match area.layer {
            Some(l) => vec![p.layer_name(l)],
            None => p
                .copper_layers()
                .into_iter()
                .map(|l| p.layer_name(l))
                .collect(),
        };
        let lo = Point::new(area.region.x, area.region.y);
        let hi = Point::new(
            area.region.x + area.region.width,
            area.region.y + area.region.height,
        );
        for layer in layers {
            out.push_str(&format!(
                "    (keepout (layer {layer}) (net 0) (rect {} {}))\n",
                point(&lo)?,
                point(&hi)?
            ));
        }
    }
    out.push_str("  )\n)\n");
    Ok(out)
}

/// Board drawing as an ASCII DXF (R12 entities): tracks become lines, vias
/// and round pads circles, oval and rectangular pads closed polylines, zones
/// and board-layer graphics outlines, arcs three-point arcs, labels text.
/// The board edge and circular cutouts are drawn on their own layer.
/// Resolve `${...}` tokens in a board text from the component it is bound
/// to: `${REFERENCE}`, `${VALUE}`, `${FOOTPRINT}` and every custom field
/// key. Unbound text and unknown tokens are returned unchanged.
pub fn board_text(p: &Project, t: &pcbcraft_doc::BoardText) -> String {
    let Some(bound) = t.component else {
        return t.text.clone();
    };
    let Some(c) = p.component(bound) else {
        return t.text.clone();
    };
    let mut out = t
        .text
        .replace("${REFERENCE}", &c.reference)
        .replace("${VALUE}", &c.value);
    if out.contains("${FOOTPRINT}") {
        let name = c
            .library_footprint
            .as_ref()
            .map_or("", |f| f.definition.name.as_str());
        out = out.replace("${FOOTPRINT}", name);
    }
    for field in &c.fields {
        let token = format!("${{{}}}", field.key);
        if out.contains(&token) {
            out = out.replace(&token, &field.value);
        }
    }
    for key in [
        "Manufacturer",
        "MPN",
        "Description",
        "Datasheet",
        "Lifecycle",
        "Suppliers",
        "Moisture level",
        "RoHS",
        "REACH",
        "Halogen free",
        "Packaging",
        "Stock",
    ] {
        let token = format!("${{{key}}}");
        if out.contains(&token) {
            out = out.replace(&token, &c.bom_value(key));
        }
    }
    for sp in &c.sourcing.suppliers {
        let key = format!("Supplier:{}", sp.supplier);
        let token = format!("${{{key}}}");
        if out.contains(&token) {
            out = out.replace(&token, sp.part_number.as_str());
        }
    }
    out
}

/// How many entities one DXF drawing may carry.
const MAX_DXF_ENTITIES: usize = 20_000;

/// Writer for one ASCII DXF R12 drawing, in millimetres, that tracks the
/// entity count and the drawing extents as entities arrive.
pub(crate) struct DxfWriter {
    entities: String,
    count: usize,
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}
impl DxfWriter {
    /// An empty drawing whose extents grow with the first entity.
    pub(crate) fn new() -> Self {
        Self {
            entities: String::new(),
            count: 0,
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        }
    }
    /// Grow the drawing extents to include a point.
    pub(crate) fn follow(&mut self, x: f64, y: f64) {
        if self.count == 0 {
            self.min_x = x;
            self.min_y = y;
            self.max_x = x;
            self.max_y = y;
        } else {
            self.min_x = self.min_x.min(x);
            self.min_y = self.min_y.min(y);
            self.max_x = self.max_x.max(x);
            self.max_y = self.max_y.max(y);
        }
    }
    /// Append one entity: its type, then the layer it belongs to, then its
    /// own group codes. R12 wants the type first; putting a placeholder
    /// entity in front makes third-party readers drop the real entity onto
    /// layer 0 and lose the layer name.
    pub(crate) fn keep(&mut self, layer: &str, kind: &str, body: String) -> Result<(), String> {
        self.count += 1;
        if self.count > MAX_DXF_ENTITIES {
            return Err("DXF export exceeds the entity limit".into());
        }
        self.entities.push_str("0\n");
        self.entities.push_str(kind);
        self.entities.push_str("\n8\n");
        self.entities.push_str(layer);
        self.entities.push('\n');
        self.entities.push_str(&body);
        Ok(())
    }
    fn line(&mut self, layer: &str, a: (f64, f64), b: (f64, f64)) -> Result<(), String> {
        self.follow(a.0, a.1);
        self.follow(b.0, b.1);
        self.keep(
            layer,
            "LINE",
            format!(
                "10\n{:.3}\n20\n{:.3}\n11\n{:.3}\n21\n{:.3}\n",
                a.0, a.1, b.0, b.1
            ),
        )
    }
    fn arc(
        &mut self,
        layer: &str,
        c: (f64, f64),
        r: f64,
        from_deg: f64,
        to_deg: f64,
    ) -> Result<(), String> {
        self.follow(c.0 - r, c.1 - r);
        self.follow(c.0 + r, c.1 + r);
        self.keep(
            layer,
            "ARC",
            format!(
                "10\n{:.3}\n20\n{:.3}\n40\n{:.3}\n50\n{:.6}\n51\n{:.6}\n",
                c.0, c.1, r, from_deg, to_deg
            ),
        )
    }
    pub(crate) fn circle(&mut self, layer: &str, x: f64, y: f64, r: f64) -> Result<(), String> {
        self.follow(x - r, y - r);
        self.follow(x + r, y + r);
        self.keep(
            layer,
            "CIRCLE",
            format!("10\n{x:.3}\n20\n{y:.3}\n40\n{r:.3}\n"),
        )
    }
    pub(crate) fn polyline(
        &mut self,
        layer: &str,
        points: &[(f64, f64)],
        closed: bool,
    ) -> Result<(), String> {
        let mut body = format!("90\n{}\n70\n{}\n", points.len(), u8::from(closed));
        for (x, y) in points {
            self.follow(*x, *y);
            body.push_str(&format!("10\n{x:.3}\n20\n{y:.3}\n"));
        }
        self.keep(layer, "LWPOLYLINE", body)
    }
    pub(crate) fn text(
        &mut self,
        layer: &str,
        x: f64,
        y: f64,
        height: f64,
        rotation: f64,
        value: &str,
    ) -> Result<(), String> {
        self.follow(x, y);
        self.keep(
            layer,
            "TEXT",
            format!("10\n{x:.3}\n20\n{y:.3}\n40\n{height:.3}\n50\n{rotation:.1}\n1\n{value}\n"),
        )
    }
    /// The whole drawing: millimetre header, one ENTITIES section, EOF.
    pub(crate) fn finish(self) -> String {
        format!(
            "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1009\n9\n$INSUNITS\n70\n4\n9\n$EXTMIN\n10\n{:.3}\n20\n{:.3}\n9\n$EXTMAX\n10\n{:.3}\n20\n{:.3}\n0\nENDSEC\n0\nSECTION\n2\nENTITIES\n{}0\nENDSEC\n0\nEOF\n",
            self.min_x, self.min_y, self.max_x, self.max_y, self.entities
        )
    }
}

/// Board as an R12 DXF drawing: edge outline, cutouts, front and back copper
/// tracks, vias, pads and silkscreen. Arcs are written as DXF arc entities;
/// pads and vias become circles or polylines. Layer names follow the
/// convention Edge, F_Cu, B_Cu, F_Pads, B_Pads, Via, Drill, F_Silk.
/// # Rules
/// - Coordinates are in the project's native units (typically mm).
/// - The entity count is capped at 50,000; exceeding it returns an error.
pub fn dxf_board(p: &Project) -> Result<String, String> {
    p.validate()?;

    fn xy(q: &pcbcraft_geom::Point) -> (f64, f64) {
        (q.x, q.y)
    }
    let mut w = DxfWriter::new();
    write_dxf_edge(&mut w, p)?;
    for c in &p.board.cutouts {
        board_edge::write_dxf_cutout(&mut w, c)?;
    }
    for t in &p.board.tracks {
        let layer = if t.layer == pcbcraft_doc::Layer::Back {
            "B_Cu"
        } else {
            "F_Cu"
        };
        match t.curve() {
            Some(arc) => {
                let deg = |a: f64| {
                    let mut d = a.to_degrees() % 360.0;
                    if d < 0.0 {
                        d += 360.0;
                    }
                    d
                };
                let end_angle = arc.start_angle + arc.sweep;
                let (from, to) = if arc.sweep >= 0.0 {
                    (arc.start_angle, end_angle)
                } else {
                    (end_angle, arc.start_angle)
                };
                w.arc(layer, xy(&arc.center), arc.radius, deg(from), deg(to))?;
            }
            None => w.line(layer, xy(&t.start), xy(&t.end))?,
        }
    }
    for v in &p.board.vias {
        w.circle("Via", v.position.x, v.position.y, v.diameter / 2.0)?;
        if v.drill > 0.0 {
            w.circle("Drill", v.position.x, v.position.y, v.drill / 2.0)?;
        }
    }
    for f in &p.board.footprints {
        for pad in &f.pads {
            let world = f.place(pad.offset);
            let back = f.board_side() == pcbcraft_doc::Layer::Back;
            let layer = if back { "B_Pads" } else { "F_Pads" };
            let geometry = match &pad.geometry {
                Some(g) => g,
                None => {
                    w.circle(layer, world.x, world.y, pad.diameter / 2.0)?;
                    continue;
                }
            };
            if geometry.shape == "circle" {
                w.circle(
                    layer,
                    world.x,
                    world.y,
                    geometry.size.x.max(geometry.size.y) / 2.0,
                )?;
            } else {
                let half_x = geometry.size.x / 2.0;
                let half_y = geometry.size.y / 2.0;
                w.polyline(
                    layer,
                    &[
                        (world.x - half_x, world.y - half_y),
                        (world.x + half_x, world.y - half_y),
                        (world.x + half_x, world.y + half_y),
                        (world.x - half_x, world.y + half_y),
                    ],
                    true,
                )?;
            }
            if let Some(drill) = &geometry.drill {
                w.circle(
                    "Drill",
                    world.x,
                    world.y,
                    drill.size.x.max(drill.size.y) / 2.0,
                )?;
            }
        }
    }
    for z in &p.board.zones {
        let layer = if z.layer == pcbcraft_doc::Layer::Back {
            "B_Cu"
        } else {
            "F_Cu"
        };
        w.polyline(layer, &z.outline.iter().map(xy).collect::<Vec<_>>(), true)?;
        for cutout in &z.cutouts {
            w.polyline(layer, &cutout.iter().map(xy).collect::<Vec<_>>(), true)?;
        }
    }
    for g in p.graphics.iter().filter(|g| g.layer == "board") {
        let layer = "Board_Graphics";
        if g.shape == "arc" && g.points.len() == 3 {
            let (a, b, c) = (g.points[0], g.points[1], g.points[2]);
            let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
            if d.abs() > 1e-9 {
                let a2 = a.x * a.x + a.y * a.y;
                let b2 = b.x * b.x + b.y * b.y;
                let c2 = c.x * c.x + c.y * c.y;
                let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
                let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
                let angle = |x: f64, y: f64| (y - uy).atan2(x - ux).to_degrees().rem_euclid(360.0);
                let x0 = angle(a.x, a.y);
                let xm = angle(b.x, b.y);
                let x1 = angle(c.x, c.y);
                let ccw = (x1 - x0).rem_euclid(360.0);
                let to_mid = (xm - x0).rem_euclid(360.0);
                let (start, end) = if to_mid <= ccw { (x0, x1) } else { (x1, x0) };
                let radius = ((a.x - ux).powi(2) + (a.y - uy).powi(2)).sqrt();
                w.follow(ux - radius, uy - radius);
                w.follow(ux + radius, uy + radius);
                w.keep(
                    layer,
                    "ARC",
                    format!(
                        "10\n{ux:.3}\n20\n{uy:.3}\n40\n{radius:.3}\n50\n{start:.3}\n51\n{end:.3}\n"
                    ),
                )?;
                continue;
            }
        }
        if let Some(outline) = g.outline() {
            let closed = g.shape != "line";
            w.polyline(layer, &outline.iter().map(xy).collect::<Vec<_>>(), closed)?;
        } else if g.shape == "text"
            && let Some(anchor) = g.points.first()
        {
            w.text(layer, anchor.x, anchor.y, g.width, g.rotation, &g.text)?;
        }
    }
    for t in &p.board.texts {
        let layer = if t.layer == pcbcraft_doc::Layer::Back {
            "B_Silk"
        } else {
            "F_Silk"
        };
        w.text(
            layer,
            t.position.x,
            t.position.y,
            t.size,
            t.rotation,
            &board_text(p, t),
        )?;
    }
    for d in &p.board.datums {
        let at = p.datum_position(d);
        w.circle("DATUMS", at.x, at.y, 1.0)?;
        w.line("DATUMS", (at.x - 1.5, at.y), (at.x + 1.5, at.y))?;
        w.line("DATUMS", (at.x, at.y - 1.5), (at.x, at.y + 1.5))?;
        w.text("DATUMS", at.x + 1.5, at.y + 1.5, 1.5, 0.0, &d.name)?;
    }
    drawn::write_dxf_layers(p, &mut w)?;
    Ok(w.finish())
}
/// A drawable entity read back from a DXF drawing file.
#[derive(Clone, Debug, PartialEq)]
pub enum DxfShape {
    Line {
        start: Point,
        end: Point,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    Arc {
        center: Point,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    Polyline {
        points: Vec<Point>,
        closed: bool,
    },
    Text {
        at: Point,
        height: f64,
        rotation: f64,
        value: String,
    },
}
/// One entity of a DXF drawing, with the layer name it was drawn on.
#[derive(Clone, Debug, PartialEq)]
pub struct DxfEntity {
    pub layer: String,
    pub shape: DxfShape,
}

#[derive(Default)]
struct DxfAcc {
    name: String,
    layer: String,
    points: Vec<Point>,
    pending_x: Option<f64>,
    pending_y: Option<f64>,
    end: Option<Point>,
    end_x: Option<f64>,
    end_y: Option<f64>,
    radius: Option<f64>,
    start_deg: Option<f64>,
    end_deg: Option<f64>,
    closed: bool,
    value: String,
}

impl DxfAcc {
    fn finish(&self) -> Result<Option<DxfShape>, String> {
        let number = |v: Option<f64>, what: &str| -> Result<f64, String> {
            v.filter(|v| v.is_finite())
                .ok_or_else(|| format!("DXF {what} is missing or not a number"))
        };
        match self.name.as_str() {
            "LINE" => {
                if self.points.len() != 1 {
                    return Err("DXF line needs one start point".into());
                }
                let end = self
                    .end
                    .filter(|p| p.valid())
                    .ok_or("DXF line needs a valid end point")?;
                let start = self.points[0];
                if !start.valid() {
                    return Err("DXF line start is out of range".into());
                }
                Ok(Some(DxfShape::Line { start, end }))
            }
            "CIRCLE" => {
                if self.points.len() != 1 {
                    return Err("DXF circle needs one centre".into());
                }
                let radius = number(self.radius, "circle radius")?;
                if radius <= 0.0 || radius > 100_000.0 {
                    return Err("DXF circle radius is out of range".into());
                }
                if !self.points[0].valid() {
                    return Err("DXF circle centre is out of range".into());
                }
                Ok(Some(DxfShape::Circle {
                    center: self.points[0],
                    radius,
                }))
            }
            "ARC" => {
                if self.points.len() != 1 {
                    return Err("DXF arc needs one centre".into());
                }
                let radius = number(self.radius, "arc radius")?;
                let start_deg = number(self.start_deg, "arc start angle")?;
                let end_deg = number(self.end_deg, "arc end angle")?;
                if radius <= 0.0 || radius > 100_000.0 {
                    return Err("DXF arc radius is out of range".into());
                }
                if !self.points[0].valid() {
                    return Err("DXF arc centre is out of range".into());
                }
                Ok(Some(DxfShape::Arc {
                    center: self.points[0],
                    radius,
                    start_deg,
                    end_deg,
                }))
            }
            "LWPOLYLINE" | "POLYLINE" => {
                if self.points.len() < 2 || self.points.len() > 4096 {
                    return Err("DXF polylines need 2 to 4096 vertices".into());
                }
                if !self.points.iter().all(|p| p.valid()) {
                    return Err("DXF polyline vertex is out of range".into());
                }
                Ok(Some(DxfShape::Polyline {
                    points: self.points.clone(),
                    closed: self.closed,
                }))
            }
            "TEXT" => {
                if self.points.len() != 1 {
                    return Err("DXF text needs one anchor".into());
                }
                if !self.points[0].valid() {
                    return Err("DXF text anchor is out of range".into());
                }
                let height = number(self.radius, "text height")?;
                if height <= 0.0 || height > 10_000.0 {
                    return Err("DXF text height is out of range".into());
                }
                if self.value.len() > 1024 {
                    return Err("DXF text is too long".into());
                }
                Ok(Some(DxfShape::Text {
                    at: self.points[0],
                    height,
                    rotation: self.start_deg.unwrap_or(0.0),
                    value: self.value.clone(),
                }))
            }
            _ => Ok(None),
        }
    }
}

/// Read the drawable entities of an ASCII DXF drawing file. Entities on
/// unsupported entity types are skipped; malformed or oversized geometry is
/// rejected. Units are taken as millimetres, matching the exporter.
pub fn dxf_entities(text: &str) -> Result<Vec<DxfEntity>, String> {
    const MAX_ENTITIES: usize = 20_000;
    let mut out: Vec<DxfEntity> = Vec::new();
    let mut in_entities = false;
    let mut section = false;
    let mut acc: Option<DxfAcc> = None;
    let mut carried_layer: Option<String> = None;
    let flush = |acc: &mut Option<DxfAcc>, out: &mut Vec<DxfEntity>| -> Result<(), String> {
        let Some(a) = acc.take() else { return Ok(()) };
        if let Some(shape) = a.finish()? {
            if out.len() >= MAX_ENTITIES {
                return Err("DXF drawing exceeds 20000 entities".into());
            }
            out.push(DxfEntity {
                layer: a.layer.clone(),
                shape,
            });
        }
        Ok(())
    };
    let mut lines = text.lines().map(|l| l.trim_end_matches('\r'));
    while let Some(first) = lines.next() {
        let second = match lines.next() {
            Some(s) => s,
            None => return Err("DXF file has an odd number of lines".into()),
        };
        let Ok(what) = first.trim().parse::<i32>() else {
            return Err(format!("DXF group code \"{first}\" is not a number"));
        };
        let value = second.trim();
        match what {
            0 => {
                flush(&mut acc, &mut out)?;
                let name = value.to_string();
                if name == "SECTION" {
                    section = true;
                    in_entities = false;
                } else if name == "ENDSEC" || name == "ENDTAB" || name == "EOF" {
                    section = false;
                    in_entities = false;
                } else if in_entities && name != "ENTITY" {
                    acc = Some(DxfAcc {
                        layer: carried_layer.take().unwrap_or_default(),
                        name,
                        ..Default::default()
                    });
                }
            }
            2 if section => {
                in_entities = value == "ENTITIES";
                section = false;
            }
            _ if in_entities => {
                if acc.is_none() {
                    if what == 8 {
                        carried_layer = Some(value.to_string());
                    }
                    continue;
                }
                let Some(a) = acc.as_mut() else { continue };
                match what {
                    8 => a.layer = value.to_string(),
                    10 | 20 | 11 | 21 => {
                        let v = value
                            .parse::<f64>()
                            .ok()
                            .filter(|v| v.is_finite())
                            .ok_or_else(|| format!("DXF coordinate \"{value}\" is not a number"))?;
                        match what {
                            10 => a.pending_x = Some(v),
                            20 => a.pending_y = Some(v),
                            11 => a.end_x = Some(v),
                            _ => a.end_y = Some(v),
                        }
                        if let (Some(x), Some(y)) = (a.pending_x, a.pending_y) {
                            a.pending_x = None;
                            a.pending_y = None;
                            a.points.push(Point::new(x, y));
                        }
                        if let (Some(x), Some(y)) = (a.end_x, a.end_y) {
                            a.end_x = None;
                            a.end_y = None;
                            a.end = Some(Point::new(x, y));
                        }
                    }
                    40 => {
                        a.radius = value.parse::<f64>().ok().filter(|v| v.is_finite());
                    }
                    50 => {
                        a.start_deg = value.parse::<f64>().ok().filter(|v| v.is_finite());
                    }
                    51 => {
                        a.end_deg = value.parse::<f64>().ok().filter(|v| v.is_finite());
                    }
                    70 => {
                        a.closed = value
                            .parse::<i64>()
                            .map(|flags| flags & 1 == 1)
                            .unwrap_or(false);
                    }
                    1 => a.value = value.to_string(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    flush(&mut acc, &mut out)?;
    Ok(out)
}

/// Board or schematic as an SVG vector image. The `view` argument must be
/// "pcb" or "schematic". Copper tracks, pads, vias, silkscreen and component
/// bodies are drawn with appropriate colors and stroke widths.
/// # Rules
/// - The viewBox is computed from the content bounds plus 16 units of margin.
/// - Coordinates are in the project's native units (typically mm).
pub fn svg(p: &Project, view: &str) -> Result<String, String> {
    p.validate()?;
    if assembly_drawing::view_is_assembly(view) {
        return assembly_drawing::drawing_svg(p, view);
    }
    if view == "fab" {
        return fab_drawing_svg(p);
    }
    if view != "pcb" && view != "schematic" {
        return Err("view must be pcb, schematic, assembly-top, assembly-bottom, or fab".into());
    }
    let (min, max) = preview_bounds(p, view);
    let frame_layout = (view == "schematic" && uses_drawing_frame(p, view))
        .then(|| drawing_frame_layout(p, 0, min, max));
    let (vb_x, vb_y, width, height) = frame_layout.as_ref().map_or(
        (
            min.x - 8.0,
            min.y - 8.0,
            (max.x - min.x).max(1.0) + 16.0,
            (max.y - min.y).max(1.0) + 16.0,
        ),
        |layout| (0.0, 0.0, layout.width_mm, layout.height_mm),
    );
    let mut s = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"1000\" height=\"680\" viewBox=\"{vb_x} {vb_y} {width} {height}\">",
    );
    if let Some(ref layout) = frame_layout {
        s.push_str(&drawing_frame_svg_fragment(p, 0, layout));
        let (origin, scale) = content_plot_transform(layout, min, max);
        s.push_str(&format!(
            "<g transform=\"translate({} {}) scale({})\" font-family=\"sans-serif\" font-size=\"1.5\" fill=\"#101c17\">",
            origin.x, origin.y, scale
        ));
    } else {
        s.push_str(&format!(
            "<rect x=\"{vb_x}\" y=\"{vb_y}\" width=\"{width}\" height=\"{height}\" fill=\"#131c29\"/><g font-family=\"sans-serif\" font-size=\"1.5\" fill=\"#dbe7f2\">",
        ));
    }
    if view == "pcb" {
        match &p.board.outline {
            Some(o) => {
                s.push_str("<polygon points=\"");
                for pt in o {
                    s.push_str(&format!("{},{} ", pt.x, pt.y));
                }
                s.push_str("\" fill=\"#193a36\" stroke=\"#5ae0bc\" stroke-width=\"0.15\"/>");
            }
            None => s.push_str(&format!("<rect width=\"{}\" height=\"{}\" rx=\"0.4\" fill=\"#193a36\" stroke=\"#5ae0bc\" stroke-width=\"0.15\"/>",p.board.width,p.board.height)),
        }
        for c in &p.board.cutouts {
            match c.as_circle() {
                Some((center, radius)) => s.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"{radius}\" fill=\"#131c29\" stroke=\"#5ae0bc\" stroke-width=\"0.1\"/>",center.x,center.y)),
                None => {
                    let points: Vec<String> = c
                        .ring(pcbcraft_doc::CUTOUT_CHORD_ERROR)
                        .iter()
                        .map(|pt| format!("{} {}", pt.x, pt.y))
                        .collect();
                    s.push_str(&format!("<polygon points=\"{}\" fill=\"#131c29\" stroke=\"#5ae0bc\" stroke-width=\"0.1\"/>", points.join(" ")));
                }
            }
        }
        for z in &p.board.zones {
            let color = if z.layer == pcbcraft_doc::Layer::Front {
                "#f58d79"
            } else {
                "#74a7ec"
            };
            let points: Vec<String> = z
                .outline
                .iter()
                .map(|pt| format!("{} {}", pt.x, pt.y))
                .collect();
            s.push_str(&format!(
                "<polygon points=\"{}\" fill=\"{color}\" fill-opacity=\"{}\" stroke=\"{color}\" stroke-width=\"0.1\"{} />",
                points.join(" "),
                if z.filled { "0.3" } else { "0" },
                if z.filled { "" } else { " stroke-dasharray=\"0.6 0.4\"" },
            ));
            for cut in &z.cutouts {
                let cut_points: Vec<String> =
                    cut.iter().map(|pt| format!("{} {}", pt.x, pt.y)).collect();
                s.push_str(&format!(
                    "<polygon points=\"{}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"0.1\" stroke-dasharray=\"0.6 0.3\"/>",
                    cut_points.join(" ")
                ));
            }
        }
        let arc_opts = GerberArcOptions::default_for(p, &serde_json::Value::Null);
        for t in &p.board.tracks {
            let color = if t.layer == pcbcraft_doc::Layer::Front {
                "#f58d79"
            } else {
                "#74a7ec"
            };
            let d = match t.curve() {
                Some(arc) if arc_opts.arcs => format!(
                    "M {} {} A {:.6} {:.6} 0 {} {} {} {}",
                    t.start.x,
                    t.start.y,
                    arc.radius,
                    arc.radius,
                    usize::from(arc.sweep.abs() > std::f64::consts::PI),
                    usize::from(arc.sweep < 0.0),
                    t.end.x,
                    t.end.y
                ),
                Some(arc) => {
                    let line: Vec<String> =
                        pcbcraft_doc::arc_polyline(&arc, arc_opts.max_deviation)
                            .into_iter()
                            .map(|pt| format!("L {} {}", pt.x, pt.y))
                            .collect();
                    format!("M {} {} {}", t.start.x, t.start.y, line.join(" "))
                }
                None => format!("M {} {} L {} {}", t.start.x, t.start.y, t.end.x, t.end.y),
            };
            s.push_str(&format!("<path d=\"{d}\" fill=\"none\" stroke=\"{color}\" stroke-width=\"{}\" stroke-linecap=\"round\"/>",t.width));
        }
        for v in &p.board.vias {
            s.push_str(&format!("<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#f58d79\" stroke=\"#f58d79\" stroke-width=\"0.05\"/>",v.position.x,v.position.y,v.diameter/2.0));
            if v.drill > 0.0 {
                s.push_str(&format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#131c29\"/>",
                    v.position.x,
                    v.position.y,
                    v.drill / 2.0
                ));
            }
        }
        for t in &p.board.texts {
            let extras = if t.rotation.abs() < 1e-9 {
                String::new()
            } else {
                format!(
                    " dominant-baseline=\"text-before-edge\" transform=\"rotate({} {} {})\"",
                    -t.rotation, t.position.x, t.position.y
                )
            };
            s.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"{}\"{}>{}</text>",
                t.position.x,
                t.position.y,
                t.size,
                if t.layer == pcbcraft_doc::Layer::Front {
                    "#dbe7f2"
                } else {
                    "#9ec5ff"
                },
                extras,
                escape(&board_text(p, t))
            ));
        }
        for d in &p.board.datums {
            let at = p.datum_position(d);
            s.push_str(&format!(
                "<g class=\"datum\" stroke=\"#7be07b\" stroke-width=\"0.1\" fill=\"none\"><circle cx=\"{x}\" cy=\"{y}\" r=\"1\"/><path d=\"M {} {y} L {} {y} M {x} {} L {x} {}\"/><text x=\"{}\" y=\"{}\" stroke=\"none\" fill=\"#7be07b\" font-size=\"1.5\">{}</text></g>",
                at.x - 1.5,
                at.x + 1.5,
                at.y - 1.5,
                at.y + 1.5,
                at.x + 1.5,
                at.y - 1.5,
                escape(&d.name),
                x = at.x,
                y = at.y
            ));
        }
        for g in p.graphics.iter().filter(|g| g.layer == "board") {
            s.push_str(&project_graphic_svg(g));
        }
        for f in &p.board.footprints {
            if let Some(library) = p
                .component(f.component)
                .and_then(|c| c.library_footprint.as_ref())
            {
                s.push_str(&format!(
                    "<g transform=\"translate({} {}) rotate({}) scale(1 -1)\">",
                    f.position.x, f.position.y, f.rotation
                ));
                for g in &library.definition.graphics {
                    let mut g = g.clone();
                    if let pcbcraft_library::Graphic::Text { text, .. } = &mut g
                        && let Some(c) = p.component(f.component)
                    {
                        *text = text
                            .replace("${REFERENCE}", &c.reference)
                            .replace("${VALUE}", &c.value)
                            .replace("%R", &c.reference)
                            .replace("%V", &c.value);
                    }
                    s.push_str(&svg_graphic(&g));
                }
                s.push_str("</g>");
            }
            for pad in &f.pads {
                let points = pad
                    .outline_points()
                    .into_iter()
                    .map(|pos| f.place(pos))
                    .collect::<Vec<_>>();
                s.push_str(&svg_path(&points, "#e6c27d", 0.0, "#e6c27d"));
                let drill = pad
                    .drill_outline_points()
                    .into_iter()
                    .map(|pos| f.place(pos))
                    .collect::<Vec<_>>();
                if !drill.is_empty() {
                    s.push_str(&format!(
                        "<g data-drill=\"{}\">{}</g>",
                        escape(&pad.number),
                        svg_path(&drill, "#131c29", 0.0, "#131c29")
                    ));
                }
            }
            if let Some(c) = p.component(f.component) {
                let (min, max) = footprint_bounds(p, f);
                let label_x = (min.x + max.x) / 2.0;
                for (label, y) in [(&c.reference, min.y - 1.2), (&c.value, max.y + 1.2)] {
                    let point = f.place(Point::new(label_x, y));
                    s.push_str(&format!("<text x=\"{}\" y=\"{}\" text-anchor=\"middle\" dominant-baseline=\"middle\" font-size=\"1\" transform=\"rotate({} {} {})\">{}</text>",point.x,point.y,-f.rotation,point.x,point.y,escape(label)));
                }
            }
        }
    } else {
        for w in &p.wires {
            if let Some(path) = p.wire_path(w) {
                let points = path
                    .iter()
                    .map(|p| format!("{},{}", p.x, p.y))
                    .collect::<Vec<_>>()
                    .join(" ");
                s.push_str(&format!("<polyline points=\"{points}\" fill=\"none\" stroke=\"#5ae0bc\" stroke-width=\"0.2\"/>"));
            }
        }
        for w in &p.drawn_wires {
            let points = w
                .points
                .iter()
                .map(|p| format!("{},{}", p.x, p.y))
                .collect::<Vec<_>>()
                .join(" ");
            s.push_str(&format!("<polyline points=\"{points}\" fill=\"none\" stroke=\"#5ae0bc\" stroke-width=\"0.2\"/>"));
        }
        for g in p.graphics.iter().filter(|g| g.layer == "schematic") {
            s.push_str(&project_graphic_svg(g));
        }
        for l in &p.labels {
            if l.kind == "junction" {
                s.push_str(&format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"0.35\" fill=\"#5ae0bc\"/>",
                    l.position.x, l.position.y
                ));
            } else {
                s.push_str(&format!(
                    "<text x=\"{}\" y=\"{}\">{}</text>",
                    l.position.x,
                    l.position.y,
                    escape(&label_text(l, p.net_name(l.net)))
                ));
            }
        }
        for f in &p.no_connects {
            if let Some(point) = p.pin_position(&f.pin) {
                s.push_str(&format!("<path d=\"M {} {} L {} {} M {} {} L {} {}\" stroke=\"#f58d79\" stroke-width=\"0.25\"/>",point.x-0.6,point.y-0.6,point.x+0.6,point.y+0.6,point.x-0.6,point.y+0.6,point.x+0.6,point.y-0.6));
            }
        }
        for c in p.components.iter().flat_map(|c| c.schematic_views()) {
            s.push_str(&format!(
                "<g transform=\"translate({} {}) rotate({})\">",
                c.position.x, c.position.y, -c.rotation
            ));
            if let Some(library) = &c.library_symbol {
                for g in library
                    .definition
                    .graphics
                    .iter()
                    .filter(|g| (g.unit == 0 || g.unit == library.unit) && g.body_style <= 1)
                {
                    s.push_str(&svg_graphic(&g.primitive));
                }
                for pin in library.definition.pins.iter().filter(|pin| {
                    (pin.unit == 0 && library.unit == 1 || pin.unit == library.unit)
                        && pin.body_style <= 1
                }) {
                    let angle = pin.angle.to_radians();
                    let end = pin.position.offset(Point::new(
                        pin.length * angle.cos(),
                        -pin.length * angle.sin(),
                    ));
                    s.push_str(&svg_path(&[pin.position, end], "#dbe7f2", 0.15, "none"));
                    s.push_str(&format!(
                        "<text x=\"{}\" y=\"{}\" font-size=\"0.9\">{}</text>",
                        pin.position.x + 0.3,
                        pin.position.y - 0.3,
                        escape(&pin.number)
                    ));
                }
            } else {
                s.push_str("<rect x=\"-3\" y=\"-1.5\" width=\"6\" height=\"3\" fill=\"#1e2c40\" stroke=\"#dbe7f2\" stroke-width=\"0.15\"/><path d=\"M -5 0 H -3 M 3 0 H 5\" stroke=\"#dbe7f2\" stroke-width=\"0.2\"/>");
            }
            s.push_str(&format!(
                "</g><text x=\"{}\" y=\"{}\" text-anchor=\"middle\">{} · {}</text>",
                c.position.x,
                c.position.y - 3.0,
                escape(&c.reference),
                escape(&c.value)
            ));
        }
    }
    s.push_str("</g></svg>");
    Ok(s)
}

/// One drawable entity read from an SVG drawing. Coordinates are board-space
/// millimetres, y up, normalised by the importer.
#[derive(Clone, Debug, PartialEq)]
pub enum SvgShape {
    Line {
        start: Point,
        end: Point,
    },
    Polyline {
        points: Vec<Point>,
        closed: bool,
    },
    Circle {
        center: Point,
        radius: f64,
    },
    Text {
        at: Point,
        height: f64,
        value: String,
    },
}
#[derive(Clone, Debug, PartialEq)]
pub struct SvgEntity {
    /// The element's stroke colour, kept only so importers can honour layer hints.
    pub layer: String,
    pub shape: SvgShape,
}
/// Parse one attribute value out of a tag body, honouring word boundaries so
/// `x1` never satisfies a search for `x`.
fn svg_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let bytes = tag.as_bytes();
    let mut from = 0usize;
    while let Some(offset) = tag[from..].find(name) {
        let start = from + offset;
        let end = start + name.len();
        let before_ok = start == 0
            || !bytes[start - 1].is_ascii_alphanumeric()
                && bytes[start - 1] != b'-'
                && bytes[start - 1] != b':';
        let mut after = end;
        while after < tag.len() && tag.as_bytes()[after].is_ascii_whitespace() {
            after += 1;
        }
        if before_ok && tag.as_bytes().get(after) == Some(&b'=') {
            let quote = tag.as_bytes().get(after + 1).copied()?;
            if quote != b'"' && quote != b'\'' {
                return None;
            }
            let value_start = after + 2;
            let value_end = tag[value_start..].find(quote as char)? + value_start;
            return Some(&tag[value_start..value_end]);
        }
        from = end;
    }
    None
}
/// Read a numeric attribute, converting the common physical units to millimetres.
fn svg_length(tag: &str, name: &str) -> Result<Option<f64>, String> {
    let Some(raw) = svg_attr(tag, name) else {
        return Ok(None);
    };
    let trimmed = raw.trim();
    let digits = trimmed
        .find(|c: char| {
            !(c.is_ascii_digit() || c == '.' || c == '-' || c == '+' || c == 'e' || c == 'E')
        })
        .unwrap_or(trimmed.len());
    let (number, unit) = trimmed.split_at(digits);
    let value: f64 = number
        .parse()
        .map_err(|_| format!("SVG attribute {name} is not a number"))?;
    if !value.is_finite() {
        return Err(format!("SVG attribute {name} is not finite"));
    }
    let scale: f64 = match unit.trim() {
        "" | "px" => 25.4 / 96.0,
        "mm" => 1.0,
        "cm" => 10.0,
        "in" => 25.4,
        "pt" => 25.4 / 72.0,
        other => {
            return Err(format!(
                "SVG attribute {name} has unsupported unit \"{other}\""
            ));
        }
    };
    Ok(Some(value * scale))
}
/// Undo the five predefined XML entities.
fn svg_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        let replaced = match tail.strip_prefix("amp;") {
            Some(t) => Some(('&', t)),
            None => match tail.strip_prefix("lt;") {
                Some(t) => Some(('<', t)),
                None => match tail.strip_prefix("gt;") {
                    Some(t) => Some(('>', t)),
                    None => match tail.strip_prefix("quot;") {
                        Some(t) => Some(('"', t)),
                        None => tail.strip_prefix("apos;").map(|t| ('\'', t)),
                    },
                },
            },
        };
        match replaced {
            Some((ch, t)) => {
                out.push(ch);
                rest = t;
            }
            None => {
                out.push('&');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}
fn svg_point(x: f64, y: f64, height: f64) -> Result<Point, String> {
    let p = Point::new(x, height - y);
    if !p.valid() {
        return Err("SVG coordinates are out of range".into());
    }
    Ok(p)
}
fn svg_numbers(list: &str) -> Result<Vec<f64>, String> {
    let mut out = Vec::new();
    for piece in list
        .split([' ', ',', '\t', '\n', '\r'])
        .filter(|p| !p.is_empty())
    {
        let value: f64 = piece
            .parse()
            .map_err(|_| format!("SVG coordinate list holds \"{piece}\""))?;
        if !value.is_finite() {
            return Err("SVG coordinate list holds a non-finite number".into());
        }
        out.push(value);
    }
    Ok(out)
}
/// Split path data into command letters and numbers, including the sign-flush
/// form where "-7" starts a new number without a separator.
fn svg_path_tokens(d: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for c in d.chars() {
        if c.is_ascii_alphabetic() || c == ',' || c.is_ascii_whitespace() {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if c.is_ascii_alphabetic() {
                out.push(c.to_string());
            }
        } else if c == '-' || c == '+' {
            if current.ends_with('e') || current.ends_with('E') {
                current.push(c);
            } else {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                current.push(c);
            }
        } else if c == '.'
            && current.contains('.')
            && !current.ends_with('e')
            && !current.ends_with('E')
        {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            current.push(c);
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}
const SVG_MAX_POINTS: usize = 256;
/// Execute a path's d commands into subpaths. Lines, moves, axis-aligned
/// segments and closes are honoured; curves and arcs are rejected outright so
/// an importer never silently drops geometry.
fn svg_path_polylines(d: &str, height: f64) -> Result<Vec<(Vec<Point>, bool)>, String> {
    let tokens = svg_path_tokens(d);
    let mut subs: Vec<(Vec<Point>, bool)> = Vec::new();
    let mut current: Vec<Point> = Vec::new();
    let mut pen = Point::default();
    let mut origin = Point::default();
    let mut index = 0usize;
    let mut command = ' ';
    let number = |tokens: &Vec<String>, i: &mut usize| -> Result<f64, String> {
        let value: f64 = tokens
            .get(*i)
            .ok_or_else(|| "SVG path ends mid-command".to_string())?
            .parse()
            .map_err(|_| "SVG path holds a non-number".to_string())?;
        if !value.is_finite() {
            return Err("SVG path holds a non-finite number".into());
        }
        *i += 1;
        Ok(value)
    };
    while index < tokens.len() {
        if let Some(letter) = tokens[index]
            .chars()
            .next()
            .filter(|c| c.is_ascii_alphabetic())
        {
            command = letter;
            index += 1;
        }
        match command {
            'M' | 'm' => {
                let x = number(&tokens, &mut index)?;
                let y = number(&tokens, &mut index)?;
                pen = if command == 'M' {
                    Point::new(x, y)
                } else {
                    Point::new(pen.x + x, pen.y + y)
                };
                if current.len() > 1 {
                    subs.push((std::mem::take(&mut current), false));
                } else {
                    current.clear();
                }
                origin = pen;
                current.push(pen);
                command = if command == 'M' { 'L' } else { 'l' };
            }
            'L' | 'l' => {
                let x = number(&tokens, &mut index)?;
                let y = number(&tokens, &mut index)?;
                pen = if command == 'L' {
                    Point::new(x, y)
                } else {
                    Point::new(pen.x + x, pen.y + y)
                };
                if current.len() >= SVG_MAX_POINTS {
                    return Err("SVG path subpath exceeds 256 points".into());
                }
                current.push(pen);
            }
            'H' | 'h' => {
                let x = number(&tokens, &mut index)?;
                pen = Point::new(if command == 'H' { x } else { pen.x + x }, pen.y);
                if current.len() >= SVG_MAX_POINTS {
                    return Err("SVG path subpath exceeds 256 points".into());
                }
                current.push(pen);
            }
            'V' | 'v' => {
                let y = number(&tokens, &mut index)?;
                pen = Point::new(pen.x, if command == 'V' { y } else { pen.y + y });
                if current.len() >= SVG_MAX_POINTS {
                    return Err("SVG path subpath exceeds 256 points".into());
                }
                current.push(pen);
            }
            'Z' | 'z' => {
                if current.len() > 1 {
                    pen = origin;
                    current.push(pen);
                    subs.push((std::mem::take(&mut current), true));
                } else {
                    current.clear();
                }
            }
            other => {
                return Err(format!(
                    "SVG path command '{other}' is not supported, only M L H V Z"
                ));
            }
        }
    }
    if current.len() > 1 {
        subs.push((current, false));
    }
    subs.into_iter()
        .map(|(points, closed)| -> Result<(Vec<Point>, bool), String> {
            Ok((
                points
                    .iter()
                    .map(|q| svg_point(q.x, q.y, height))
                    .collect::<Result<Vec<_>, _>>()?,
                closed,
            ))
        })
        .collect::<Result<Vec<_>, _>>()
}
/// Read the drawable entities of an SVG drawing as board graphics material.
/// Lines, polylines, polygons, rectangles, circles, simple paths and text are
/// honoured; groups are descended into and unsupported elements are skipped.
/// The page height from the root tag flips y so the drawing lands y-up, and
/// units convert to millimetres.
pub fn svg_entities(text: &str) -> Result<Vec<SvgEntity>, String> {
    const MAX_ENTITIES: usize = 512;
    if text.len() > 1_048_576 {
        return Err("SVG drawing exceeds 1 MiB".into());
    }
    let open = text
        .find("<svg")
        .ok_or_else(|| "not an SVG drawing: no <svg> root".to_string())?;
    let open_end = text[open..]
        .find('>')
        .ok_or_else(|| "unclosed <svg> tag".to_string())?;
    let root = &text[open..open + open_end];
    let height = match svg_length(root, "height")? {
        Some(h) => h,
        None => match svg_attr(root, "viewBox").map(svg_numbers) {
            Some(Ok(v)) if v.len() >= 4 => v[3],
            _ => 100.0,
        },
    };
    if !(height.is_finite() && height > 0.0 && height <= 100_000.0) {
        return Err("SVG page height is out of range".into());
    }
    let mut out: Vec<SvgEntity> = Vec::new();
    let mut depth = 0usize;
    let mut cursor = open + open_end + 1;
    let push = |shape: SvgShape, layer: String, out: &mut Vec<SvgEntity>| -> Result<(), String> {
        if out.len() >= MAX_ENTITIES {
            return Err("SVG drawing exceeds 512 entities".into());
        }
        out.push(SvgEntity { layer, shape });
        Ok(())
    };
    while let Some(lt) = text[cursor..].find('<') {
        let at = cursor + lt;
        let rest = &text[at..];
        if rest.starts_with("<!--") {
            let end = rest
                .find("-->")
                .ok_or_else(|| "unterminated SVG comment".to_string())?;
            cursor = at + end + 3;
            continue;
        }
        if rest.starts_with("<?") || rest.starts_with("<!") {
            let end = rest
                .find('>')
                .ok_or_else(|| "unclosed SVG tag".to_string())?;
            cursor = at + end + 1;
            continue;
        }
        if rest.starts_with("</") {
            let end = rest
                .find('>')
                .ok_or_else(|| "unclosed SVG tag".to_string())?;
            depth = depth.saturating_sub(1);
            cursor = at + end + 1;
            continue;
        }
        let end = rest
            .find('>')
            .ok_or_else(|| "unclosed SVG tag".to_string())?;
        let self_closed = rest.as_bytes()[end - 1] == b'/';
        let tag = rest[1..end - if self_closed { 1 } else { 0 }].trim_start();
        let name_len = tag
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == ':'))
            .unwrap_or(tag.len());
        let name = tag[..name_len].to_ascii_lowercase();
        let inside = depth == 0;
        if !self_closed {
            depth += 1;
        }
        cursor = at + end + 1;
        if !inside {
            continue;
        }
        let stroke = svg_attr(tag, "stroke").unwrap_or("");
        let layer = if stroke.eq_ignore_ascii_case("none") {
            String::new()
        } else {
            stroke.to_string()
        };
        match name.as_str() {
            "line" => {
                let (Some(x1), Some(y1), Some(x2), Some(y2)) = (
                    svg_length(tag, "x1")?,
                    svg_length(tag, "y1")?,
                    svg_length(tag, "x2")?,
                    svg_length(tag, "y2")?,
                ) else {
                    return Err("SVG line needs x1 y1 x2 y2".into());
                };
                push(
                    SvgShape::Line {
                        start: svg_point(x1, y1, height)?,
                        end: svg_point(x2, y2, height)?,
                    },
                    layer,
                    &mut out,
                )?;
            }
            "polyline" | "polygon" => {
                let raw = svg_attr(tag, "points")
                    .ok_or_else(|| "SVG polygon has no points".to_string())?;
                let numbers = svg_numbers(raw)?;
                if numbers.len() < 4 || numbers.len() % 2 != 0 {
                    return Err("SVG points list needs at least two pairs".into());
                }
                if numbers.len() / 2 > SVG_MAX_POINTS {
                    return Err("SVG polygon exceeds 256 points".into());
                }
                let points = numbers
                    .chunks(2)
                    .map(|q| svg_point(q[0], q[1], height))
                    .collect::<Result<Vec<_>, _>>()?;
                push(
                    SvgShape::Polyline {
                        points,
                        closed: name == "polygon",
                    },
                    layer,
                    &mut out,
                )?;
            }
            "rect" => {
                let x = svg_length(tag, "x")?.unwrap_or(0.0);
                let y = svg_length(tag, "y")?.unwrap_or(0.0);
                let (Some(w), Some(h)) = (svg_length(tag, "width")?, svg_length(tag, "height")?)
                else {
                    return Err("SVG rect needs width and height".into());
                };
                if w <= 0.0 || h <= 0.0 || w > 100_000.0 || h > 100_000.0 {
                    return Err("SVG rect size is out of range".into());
                }
                let corners = [
                    svg_point(x, y, height)?,
                    svg_point(x + w, y, height)?,
                    svg_point(x + w, y + h, height)?,
                    svg_point(x, y + h, height)?,
                ];
                push(
                    SvgShape::Polyline {
                        points: corners.to_vec(),
                        closed: true,
                    },
                    layer,
                    &mut out,
                )?;
            }
            "circle" => {
                let cx = svg_length(tag, "cx")?.ok_or_else(|| "SVG circle needs cx".to_string())?;
                let cy = svg_length(tag, "cy")?.ok_or_else(|| "SVG circle needs cy".to_string())?;
                let r = svg_length(tag, "r")?.ok_or_else(|| "SVG circle needs r".to_string())?;
                if r <= 0.0 || r > 1_000.0 {
                    return Err("SVG circle radius is out of range".into());
                }
                push(
                    SvgShape::Circle {
                        center: svg_point(cx, cy, height)?,
                        radius: r,
                    },
                    layer,
                    &mut out,
                )?;
            }
            "path" => {
                let d = svg_attr(tag, "d").ok_or_else(|| "SVG path has no d".to_string())?;
                for (points, closed) in svg_path_polylines(d, height)? {
                    if points.len() < 2 {
                        continue;
                    }
                    push(
                        SvgShape::Polyline { points, closed },
                        layer.to_string(),
                        &mut out,
                    )?;
                }
            }
            "text" => {
                let x = svg_length(tag, "x")?.unwrap_or(0.0);
                let y = svg_length(tag, "y")?.unwrap_or(0.0);
                let size = svg_length(tag, "font-size")?.unwrap_or(2.5);
                if size <= 0.0 || size > 1_000.0 {
                    return Err("SVG text size is out of range".into());
                }
                let close = text[cursor..]
                    .find("</text>")
                    .ok_or_else(|| "unclosed SVG text".to_string())?;
                let value = svg_unescape(&text[cursor..cursor + close]);
                cursor += close + 7;
                depth = depth.saturating_sub(1);
                if value.len() > 128 {
                    return Err("SVG text is too long".into());
                }
                push(
                    SvgShape::Text {
                        at: svg_point(x, y, height)?,
                        height: size,
                        value,
                    },
                    layer,
                    &mut out,
                )?;
            }
            "g" => {}
            _ => {}
        }
    }
    Ok(out)
}

/// One component inside a sheet file, placed from a built-in symbol template.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SheetComponent {
    pub kind: String,
    pub reference: Option<String>,
    pub value: Option<String>,
    pub position: Point,
    pub rotation: f64,
    pub fields: Vec<(String, String)>,
}
/// One hierarchy port inside a sheet file; the net is named, never an id.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SheetPort {
    pub name: String,
    pub position: Point,
    pub net: Option<String>,
}
/// A schematic page written as JSON that imports as a new sheet.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SheetFile {
    pub name: Option<String>,
    pub components: Vec<SheetComponent>,
    pub ports: Vec<SheetPort>,
}

const SHEET_MAX_COMPONENTS: usize = 256;
const SHEET_MAX_PORTS: usize = 64;
const SHEET_MAX_FIELDS: usize = 32;

fn sheet_keys(
    object: &serde_json::Map<String, serde_json::Value>,
    allowed: &[&str],
    what: &str,
) -> Result<(), String> {
    for key in object.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("{what} has an unexpected key {key}"));
        }
    }
    Ok(())
}

fn sheet_opt_text<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
    max: usize,
    what: &str,
) -> Result<Option<&'a str>, String> {
    match object.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) if text.len() <= max => Ok(Some(text.as_str())),
        Some(_) => Err(format!(
            "{what} has a {key} that is not text or is longer than {max} bytes"
        )),
    }
}

fn sheet_text<'a>(
    object: &'a serde_json::Map<String, serde_json::Value>,
    key: &str,
    max: usize,
    what: &str,
) -> Result<&'a str, String> {
    sheet_opt_text(object, key, max, what)?
        .filter(|text| !text.is_empty())
        .ok_or_else(|| format!("{what} has no {key}"))
}

fn sheet_point(value: &serde_json::Value, what: &str) -> Result<Point, String> {
    let object = value
        .as_object()
        .ok_or_else(|| format!("{what} has a position that is not an object"))?;
    sheet_keys(object, &["x", "y"], &format!("{what} position"))?;
    let number = |key: &str| -> Result<f64, String> {
        object
            .get(key)
            .and_then(|v| v.as_f64())
            .ok_or_else(|| format!("{what} has a position {key} that is not a number"))
    };
    let point = Point::new(number("x")?, number("y")?);
    if !point.valid() {
        return Err(format!("{what} has a position outside the allowed range"));
    }
    Ok(point)
}

fn sheet_rotation(
    object: &serde_json::Map<String, serde_json::Value>,
    what: &str,
) -> Result<f64, String> {
    match object.get("rotation") {
        None | Some(serde_json::Value::Null) => Ok(0.0),
        Some(serde_json::Value::Number(n)) => n
            .as_f64()
            .filter(|v| v.is_finite())
            .ok_or_else(|| format!("{what} has a rotation that is not a finite number")),
        Some(_) => Err(format!("{what} has a rotation that is not a number")),
    }
}

/// Read a schematic page written as JSON: components placed from the built-in
/// symbol templates plus hierarchy ports named by their net. Unknown keys are
/// refused and every count, name and position is bounded so a typo fails
/// loudly instead of importing half a page.
pub fn sheet_file(text: &str) -> Result<SheetFile, String> {
    if text.len() > 1 << 20 {
        return Err("sheet file exceeds 1 MiB".into());
    }
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|e| format!("sheet file is not valid JSON: {e}"))?;
    let root = value
        .as_object()
        .ok_or_else(|| "sheet file is not a JSON object".to_string())?;
    sheet_keys(root, &["name", "components", "ports"], "the sheet file")?;
    let mut out = SheetFile {
        name: sheet_opt_text(root, "name", 128, "the sheet file")?.map(str::to_owned),
        ..Default::default()
    };
    match root.get("components") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(items)) if items.len() <= SHEET_MAX_COMPONENTS => {
            for item in items {
                let object = item
                    .as_object()
                    .ok_or_else(|| "a component is not a JSON object".to_string())?;
                sheet_keys(
                    object,
                    &[
                        "kind",
                        "reference",
                        "value",
                        "position",
                        "rotation",
                        "fields",
                    ],
                    "a component",
                )?;
                let position = object
                    .get("position")
                    .ok_or_else(|| "a component has no position".to_string())
                    .and_then(|v| sheet_point(v, "a component"))?;
                let mut fields: Vec<(String, String)> = Vec::new();
                match object.get("fields") {
                    None | Some(serde_json::Value::Null) => {}
                    Some(serde_json::Value::Array(list)) if list.len() <= SHEET_MAX_FIELDS => {
                        let mut keys: Vec<String> = Vec::new();
                        for entry in list {
                            let object = entry
                                .as_object()
                                .ok_or_else(|| "a field is not a JSON object".to_string())?;
                            sheet_keys(object, &["key", "value"], "a field")?;
                            let key = sheet_text(object, "key", 64, "a field")?;
                            if keys.iter().any(|k| k == key) {
                                return Err(format!(
                                    "field {key} is written twice on one component"
                                ));
                            }
                            keys.push(key.to_owned());
                            let value =
                                sheet_opt_text(object, "value", 256, "a field")?.unwrap_or("");
                            fields.push((key.to_owned(), value.to_owned()));
                        }
                    }
                    Some(serde_json::Value::Array(_)) => {
                        return Err("a component carries more than 32 fields".into());
                    }
                    Some(_) => return Err("component fields are not an array".into()),
                }
                out.components.push(SheetComponent {
                    kind: sheet_text(object, "kind", 64, "a component")?.to_owned(),
                    reference: sheet_opt_text(object, "reference", 64, "a component")?
                        .filter(|text| !text.is_empty())
                        .map(str::to_owned),
                    value: sheet_opt_text(object, "value", 256, "a component")?.map(str::to_owned),
                    position,
                    rotation: sheet_rotation(object, "a component")?,
                    fields,
                });
            }
        }
        Some(serde_json::Value::Array(_)) => {
            return Err("the sheet file holds more than 256 components".into());
        }
        Some(_) => return Err("sheet components are not an array".into()),
    }
    match root.get("ports") {
        None | Some(serde_json::Value::Null) => {}
        Some(serde_json::Value::Array(items)) if items.len() <= SHEET_MAX_PORTS => {
            for item in items {
                let object = item
                    .as_object()
                    .ok_or_else(|| "a port is not a JSON object".to_string())?;
                sheet_keys(object, &["name", "position", "net"], "a port")?;
                let name = sheet_text(object, "name", 63, "a port")?;
                if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                    return Err("a port name must be 1 to 63 letters, digits or underscores".into());
                }
                let position = object
                    .get("position")
                    .ok_or_else(|| "a port has no position".to_string())
                    .and_then(|v| sheet_point(v, "a port"))?;
                let net = sheet_opt_text(object, "net", 128, "a port")?
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned);
                out.ports.push(SheetPort {
                    name: name.to_owned(),
                    position,
                    net,
                });
            }
        }
        Some(serde_json::Value::Array(_)) => {
            return Err("the sheet file holds more than 64 ports".into());
        }
        Some(_) => return Err("sheet ports are not an array".into()),
    }
    if out.components.is_empty() && out.ports.is_empty() {
        return Err("the sheet file has nothing to import".into());
    }
    Ok(out)
}

/// A bounded CPU preview for headless MCP. The desktop has its own actual UI capture.
pub fn preview_png(p: &Project, view: &str) -> Result<Vec<u8>, String> {
    p.validate()?;
    if view != "pcb" && view != "schematic" {
        return Err("view must be pcb or schematic".into());
    }
    let mut image = image::RgbImage::from_pixel(1000, 680, image::Rgb([19, 28, 41]));
    let (mut min, mut max) = preview_bounds(p, view);
    let scale = if view == "pcb" {
        (880.0 / p.board.width).min(560.0 / p.board.height)
    } else {
        min = min.offset(Point::new(-4.0, -4.0));
        max = max.offset(Point::new(4.0, 4.0));
        (880.0 / (max.x - min.x).max(1.0)).min(560.0 / (max.y - min.y).max(1.0))
    };
    let to_pixel =
        |p: Point| Point::new(60.0 + (p.x - min.x) * scale, 60.0 + (p.y - min.y) * scale);
    if view == "pcb" {
        let w = (p.board.width * scale).min(880.0) as u32;
        let h = (p.board.height * scale).min(560.0) as u32;
        for x in 60..60 + w {
            for y in 60..60 + h {
                image.put_pixel(x, y, image::Rgb([25, 58, 54]));
            }
        }
        for c in &p.board.cutouts {
            match c.as_circle() {
                Some((center, radius)) => {
                    disk(&mut image, to_pixel(center), radius * scale, [19, 28, 41])
                }
                None => {
                    let points: Vec<Point> = c
                        .ring(pcbcraft_doc::CUTOUT_CHORD_ERROR)
                        .iter()
                        .map(|pt| to_pixel(*pt))
                        .collect();
                    fill_polygon(&mut image, &points, [19, 28, 41]);
                }
            }
        }
        for z in &p.board.zones {
            let color = if z.layer == pcbcraft_doc::Layer::Front {
                [245, 141, 121]
            } else {
                [116, 167, 236]
            };
            let points: Vec<Point> = z.outline.iter().map(|pt| to_pixel(*pt)).collect();
            if z.filled {
                fill_polygon(&mut image, &points, color);
            } else {
                for w in points.windows(2) {
                    line(&mut image, w[0], w[1], 0.6, color);
                }
            }
            for cut in &z.cutouts {
                let points: Vec<Point> = cut.iter().map(|pt| to_pixel(*pt)).collect();
                fill_polygon(&mut image, &points, [25, 58, 54]);
            }
        }
        for t in &p.board.tracks {
            let color = if t.layer == pcbcraft_doc::Layer::Front {
                [245, 141, 121]
            } else {
                [116, 167, 236]
            };
            match t.curve() {
                Some(arc) => {
                    let steps = 16;
                    for i in 0..steps {
                        let a = to_pixel(arc.point_at(i as f64 / steps as f64));
                        let b = to_pixel(arc.point_at((i + 1) as f64 / steps as f64));
                        line(&mut image, a, b, t.width * scale / 2.0, color);
                    }
                }
                None => {
                    line(
                        &mut image,
                        to_pixel(t.start),
                        to_pixel(t.end),
                        t.width * scale / 2.0,
                        color,
                    );
                }
            }
        }
        for v in &p.board.vias {
            let point = to_pixel(v.position);
            let radius = (v.diameter / 2.0 * scale).max(1.0);
            line(
                &mut image,
                Point::new(point.x - radius, point.y),
                Point::new(point.x + radius, point.y),
                radius * 2.0,
                [245, 141, 121],
            );
            if v.drill > 0.0 {
                let hole = (v.drill / 2.0 * scale).max(0.5);
                line(
                    &mut image,
                    Point::new(point.x - hole, point.y),
                    Point::new(point.x + hole, point.y),
                    hole * 2.0,
                    [19, 28, 41],
                );
            }
        }
        for g in p.graphics.iter().filter(|g| g.layer == "board") {
            for pair in g.outline().unwrap_or_default().windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    line(&mut image, to_pixel(*a), to_pixel(*b), 1.0, [220, 220, 220]);
                }
            }
        }
        for f in &p.board.footprints {
            if let Some(library) = p
                .component(f.component)
                .and_then(|c| c.library_footprint.as_ref())
            {
                for g in &library.definition.graphics {
                    png_graphic(&mut image, g, |point| to_pixel(f.place(point)), scale);
                }
            }
            for pad in &f.pads {
                let points = pad
                    .outline_points()
                    .into_iter()
                    .map(|pos| to_pixel(f.place(pos)))
                    .collect::<Vec<_>>();
                polygon(&mut image, &points, [230, 194, 125]);
                let drill = pad
                    .drill_outline_points()
                    .into_iter()
                    .map(|pos| to_pixel(f.place(pos)))
                    .collect::<Vec<_>>();
                polygon(&mut image, &drill, [19, 28, 41]);
            }
        }
    } else {
        for w in &p.wires {
            if let Some(points) = p.wire_path(w) {
                for pair in points.windows(2) {
                    if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                        line(&mut image, to_pixel(*a), to_pixel(*b), 1.0, [90, 224, 188]);
                    }
                }
            }
        }
        for w in &p.drawn_wires {
            for pair in w.points.windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    line(&mut image, to_pixel(*a), to_pixel(*b), 1.0, [90, 224, 188]);
                }
            }
        }
        for g in p.graphics.iter().filter(|g| g.layer == "schematic") {
            if g.shape == "text" && !g.text.is_empty() {
                let anchor = g.points.first().copied().unwrap_or_default();
                let size = g.width.max(0.5);
                for (a, b) in silk_font::text_strokes(&g.text, anchor, size, 0.0) {
                    line(
                        &mut image,
                        to_pixel(a),
                        to_pixel(b),
                        0.15 * scale,
                        [90, 224, 188],
                    );
                }
                continue;
            }
            for pair in g.outline().unwrap_or_default().windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    line(&mut image, to_pixel(*a), to_pixel(*b), 1.0, [90, 224, 188]);
                }
            }
        }
        for l in p.labels.iter().filter(|l| l.kind == "junction") {
            let point = to_pixel(l.position);
            line(
                &mut image,
                Point::new(point.x - 2.0, point.y),
                Point::new(point.x + 2.0, point.y),
                2.0,
                [90, 224, 188],
            );
        }
        for f in &p.no_connects {
            if let Some(anchor) = p.pin_position(&f.pin) {
                let point = to_pixel(anchor);
                line(
                    &mut image,
                    Point::new(point.x - 3.0, point.y - 3.0),
                    Point::new(point.x + 3.0, point.y + 3.0),
                    1.0,
                    [245, 141, 121],
                );
                line(
                    &mut image,
                    Point::new(point.x - 3.0, point.y + 3.0),
                    Point::new(point.x + 3.0, point.y - 3.0),
                    1.0,
                    [245, 141, 121],
                );
            }
        }
        for c in p.components.iter().flat_map(|c| c.schematic_views()) {
            if let Some(library) = &c.library_symbol {
                for g in library
                    .definition
                    .graphics
                    .iter()
                    .filter(|g| (g.unit == 0 || g.unit == library.unit) && g.body_style <= 1)
                {
                    png_graphic(
                        &mut image,
                        &g.primitive,
                        |point| to_pixel(c.position.offset(point.rotate(-c.rotation))),
                        scale,
                    );
                }
                for pin in library.definition.pins.iter().filter(|pin| {
                    (pin.unit == 0 && library.unit == 1 || pin.unit == library.unit)
                        && pin.body_style <= 1
                }) {
                    if !pin.visible {
                        continue;
                    }
                    let end = pin.stem_end();
                    line(
                        &mut image,
                        to_pixel(c.position.offset(pin.position.rotate(-c.rotation))),
                        to_pixel(c.position.offset(end.rotate(-c.rotation))),
                        0.7,
                        [219, 231, 242],
                    );
                    schematic_pin_decorations_png(&mut image, pin, &|point| {
                        to_pixel(c.position.offset(point.rotate(-c.rotation)))
                    });
                }
                continue;
            }
            let outline = [
                Point::new(-3.0, -1.5),
                Point::new(3.0, -1.5),
                Point::new(3.0, 1.5),
                Point::new(-3.0, 1.5),
                Point::new(-3.0, -1.5),
            ];
            for pair in outline.windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    line(
                        &mut image,
                        to_pixel(c.position.offset(a.rotate(-c.rotation))),
                        to_pixel(c.position.offset(b.rotate(-c.rotation))),
                        1.0,
                        [219, 231, 242],
                    );
                }
            }
            for pin in &c.pins {
                line(
                    &mut image,
                    to_pixel(c.position.offset(pin.offset.rotate(-c.rotation))),
                    to_pixel(
                        c.position.offset(
                            Point::new(pin.offset.x.signum() * 3.0, 0.0).rotate(-c.rotation),
                        ),
                    ),
                    1.0,
                    [219, 231, 242],
                );
            }
        }
    }
    let mut bytes = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut bytes, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(bytes.into_inner())
}
fn disk(image: &mut image::RgbImage, p: Point, r: f64, color: [u8; 3]) {
    let radius = r.clamp(0.7, 1200.0);
    let left = (p.x - radius).max(0.0) as u32;
    let right = (p.x + radius).min(999.0) as u32;
    let top = (p.y - radius).max(0.0) as u32;
    let bottom = (p.y + radius).min(679.0) as u32;
    for x in left..=right {
        for y in top..=bottom {
            if Point::new(x as f64, y as f64).distance(p) <= radius {
                image.put_pixel(x, y, image::Rgb(color));
            }
        }
    }
}
fn line(image: &mut image::RgbImage, a: Point, b: Point, r: f64, color: [u8; 3]) {
    // Pixel-space bounding scan clips hostile/out-of-view geometry without long stepping loops.
    let radius = r.clamp(0.7, 1200.0);
    let left = (a.x.min(b.x) - radius).max(0.0) as u32;
    let right = (a.x.max(b.x) + radius).min(999.0) as u32;
    let top = (a.y.min(b.y) - radius).max(0.0) as u32;
    let bottom = (a.y.max(b.y) + radius).min(679.0) as u32;
    for x in left..=right {
        for y in top..=bottom {
            if pcbcraft_geom::point_segment(Point::new(x as f64, y as f64), a, b) <= radius {
                image.put_pixel(x, y, image::Rgb(color));
            }
        }
    }
}

fn fill_polygon(image: &mut image::RgbImage, points: &[Point], color: [u8; 3]) {
    // Scanline fill in pixel space: pixel centres inside the polygon get the
    // zone colour. Hostile or off-view geometry is clipped to the image.
    if points.len() < 3 {
        return;
    }
    let top = points
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
        .max(0.0) as u32;
    let bottom = points
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max)
        .min(679.0) as u32;
    for y in top..=bottom {
        let row = f64::from(y) + 0.5;
        let mut crossings: Vec<f64> = vec![];
        for edge in points.windows(2) {
            let (a, b) = (edge[0], edge[1]);
            if (a.y > row) != (b.y > row) {
                crossings.push(a.x + (row - a.y) * (b.x - a.x) / (b.y - a.y));
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let left = pair[0].max(0.0) as u32;
            let right = (pair[1].min(999.0) as u32).min(999);
            for x in left..=right {
                image.put_pixel(x, y, image::Rgb(color));
            }
        }
    }
}

// ---- Library text writers -------------------------------------------------

/// Quote a value as a library text token, or emit it bare when it is a
/// simple word.
fn lib_token(value: &str, default: &str) -> String {
    let value = if value.is_empty() { default } else { value };
    if value
        .chars()
        .any(|c| matches!(c, ' ' | '\t' | '\n' | '\r' | '"' | '(' | ')' | '\0'))
    {
        lib_text(value)
    } else {
        value.to_owned()
    }
}

/// Quote a value as a library text string with escapes the reader decodes.
fn lib_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for c in value.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn lib_xy(x: f64, y: f64) -> String {
    format!("{x} {y}")
}

/// Emit one artwork primitive. Library symbol bodies are stored y-up while
/// the file frame is y-down, so `flip` mirrors every ordinate back.
fn lib_graphic(graphic: &pcbcraft_library::Graphic, flip: bool) -> String {
    use pcbcraft_library::Graphic;
    let y = |v: f64| if flip { -v } else { v };
    match graphic {
        Graphic::Line {
            start,
            end,
            width,
            layer,
        } => format!(
            "(fp_line (start {}) (end {}) (stroke (width {width})) (layer {}))",
            lib_xy(start.x, y(start.y)),
            lib_xy(end.x, y(end.y)),
            lib_layer(layer)
        ),
        Graphic::Rectangle {
            start,
            end,
            width,
            fill,
            layer,
        } => format!(
            "(fp_rect (start {}) (end {}) (stroke (width {width})) (fill (type {})) (layer {}))",
            lib_xy(start.x, y(start.y)),
            lib_xy(end.x, y(end.y)),
            lib_token(fill, "none"),
            lib_layer(layer)
        ),
        Graphic::Circle {
            center,
            radius,
            width,
            fill,
            layer,
        } => format!(
            "(fp_circle (center {}) (end {}) (stroke (width {width})) (fill (type {})) (layer {}))",
            lib_xy(center.x, y(center.y)),
            lib_xy(center.x + radius, y(center.y)),
            lib_token(fill, "none"),
            lib_layer(layer)
        ),
        Graphic::Arc {
            start,
            mid,
            end,
            width,
            layer,
        } => format!(
            "(fp_arc (start {}) (mid {}) (end {}) (stroke (width {width})) (layer {}))",
            lib_xy(start.x, y(start.y)),
            lib_xy(mid.x, y(mid.y)),
            lib_xy(end.x, y(end.y)),
            lib_layer(layer)
        ),
        Graphic::Polyline {
            points,
            width,
            fill,
            layer,
        } => format!(
            "(fp_poly (pts {}) (stroke (width {width})) (fill (type {})) (layer {}))",
            points
                .iter()
                .map(|p| format!("(xy {} {})", p.x, y(p.y)))
                .collect::<Vec<_>>()
                .join(" "),
            lib_token(fill, "none"),
            lib_layer(layer)
        ),
        Graphic::Text {
            position,
            angle,
            text,
            size,
            layer,
        } => format!(
            "(fp_text graphics {} (at {} {} {angle}) (effects (font (size {} {}))) (layer {}))",
            lib_text(text),
            position.x,
            y(position.y),
            size.x,
            size.y,
            lib_layer(layer)
        ),
    }
}

fn lib_layer(layer: &str) -> String {
    lib_text(layer)
}

/// Append stored source text under `indent`. Lines after the first lose the
/// indent they carried in their original file, so writing the same text twice
/// never makes it drift to the right.
fn append_indented_source(out: &mut String, source: &str, indent: &str) {
    let lines: Vec<&str> = source.trim().lines().collect();
    let carried = lines
        .iter()
        .skip(1)
        .filter(|l| !l.trim().is_empty())
        .map(|l| l.len() - l.trim_start().len())
        .min()
        .unwrap_or(0);
    for (i, line) in lines.iter().enumerate() {
        out.push_str(indent);
        out.push_str(if i == 0 {
            line
        } else {
            let cut = line.len() - line.trim_start().len();
            &line[cut.min(carried)..]
        });
        out.push('\n');
    }
}

fn append_retained_nodes(out: &mut String, retained: &[String], indent: &str) {
    for node in retained {
        append_indented_source(out, node, indent);
    }
}

/// True when the pad's stored source text still reads back as exactly this
/// pad, so the original text can be written instead of a regenerated copy.
fn pad_source_is_current(pad: &pcbcraft_library::FootprintPad) -> bool {
    if pad.raw_source.trim().is_empty() {
        return false;
    }
    let wrapped = format!("(footprint \"probe\"\n{}\n)", pad.raw_source);
    let Ok(read) = pcbcraft_library::read_footprint(&wrapped) else {
        return false;
    };
    let [first] = read.pads.as_slice() else {
        return false;
    };
    let mut a = first.clone();
    let mut b = pad.clone();
    a.raw_source.clear();
    b.raw_source.clear();
    a == b
}

/// True when the model's stored source text still reads back as this model.
fn model_source_is_current(model: &pcbcraft_library::Model3D) -> bool {
    if model.raw_source.trim().is_empty() {
        return false;
    }
    let wrapped = format!("(footprint \"probe\"\n{}\n)", model.raw_source);
    let Ok(read) = pcbcraft_library::read_footprint(&wrapped) else {
        return false;
    };
    let Some(first) = read.model else {
        return false;
    };
    let mut a = first;
    let mut b = model.clone();
    a.raw_source.clear();
    b.raw_source.clear();
    a == b
}

/// One keepout area of a footprint as a source node, with the given layer names and corners.
fn keepout_node(
    area: &pcbcraft_library::FootprintKeepout,
    layers: &[String],
    outline: &[Point],
) -> String {
    let rule = |forbidden: bool| if forbidden { "not_allowed" } else { "allowed" };
    // A turned part leaves noise in the last digits; a nanometre is enough. `+ 0.0` drops -0.
    let fine = |v: f64| (v * 1e6).round() / 1e6 + 0.0;
    let layers: Vec<String> = layers.iter().map(|l| lib_text(l)).collect();
    let name = if area.name.is_empty() {
        String::new()
    } else {
        format!(" (name {})", lib_text(&area.name))
    };
    let corners: Vec<String> = outline
        .iter()
        .map(|p| format!("(xy {} {})", fine(p.x), fine(p.y)))
        .collect();
    format!(
        "  (zone (layers {}){name} (hatch full 0.508) (connect_pads (clearance 0)) (min_thickness 0.254) (keepout (tracks {}) (vias {}) (pads {}) (copperpour {}) (footprints {})) (fill (thermal_gap 0.508) (thermal_bridge_width 0.508)) (polygon (pts {})))\n",
        layers.join(" "),
        rule(area.tracks),
        rule(area.vias),
        rule(area.pads),
        rule(area.copper_pour),
        rule(area.footprints),
        corners.join(" ")
    )
}

/// Format one footprint definition as a footprint library text file. The
/// result re-parses to the same pads, artwork, model reference and rule
/// overrides; placed footprint and board state are untouched. Pads and the
/// model whose stored source still matches their fields are written from
/// that source, and nodes the reader kept as `retained` follow the body, so
/// an unedited definition loses nothing.
pub fn footprint_library_text(
    footprint: &pcbcraft_library::FootprintDefinition,
) -> Result<String, String> {
    footprint
        .validate()
        .map_err(|e| format!("footprint is invalid: {e}"))?;
    let mut out = format!(
        "(footprint {}\n  (version 20260206)\n  (generator pcbcraft)\n  (layer \"F.Cu\")\n",
        lib_text(&footprint.name)
    );
    if !footprint.description.is_empty() {
        out.push_str(&format!("  (descr {})\n", lib_text(&footprint.description)));
    }
    if !footprint.keywords.is_empty() {
        out.push_str(&format!("  (tags {})\n", lib_text(&footprint.keywords)));
    }
    out.push_str("  (property \"Reference\" \"REF**\" (at 0 0 0) (layer \"F.SilkS\") (effects (font (size 1.27 1.27) (thickness 0.15))))\n");
    out.push_str(&format!(
        "  (property \"Value\" {} (at 0 0 0) (layer \"F.Fab\") (effects (font (size 1.27 1.27) (thickness 0.15))))\n",
        lib_text(&footprint.name)
    ));
    let smd = footprint.pads.iter().any(|p| p.pad_type == "smd");
    out.push_str(&format!(
        "  (attr {})\n",
        if smd { "smd" } else { "through_hole" }
    ));
    for pad in &footprint.pads {
        if pad_source_is_current(pad) {
            append_indented_source(&mut out, &pad.raw_source, "  ");
            continue;
        }
        out.push_str(&format!(
            "  (pad {} {} {} (at {} {} {}) (size {} {})",
            lib_text(&pad.number),
            lib_token(&pad.pad_type, "smd"),
            lib_token(&pad.shape, "circle"),
            pad.position.x,
            pad.position.y,
            pad.rotation,
            pad.size.x,
            pad.size.y
        ));
        if let Some(drill) = &pad.drill {
            if drill.size.x != drill.size.y {
                out.push_str(&format!(" (drill oval {} {}", drill.size.x, drill.size.y));
            } else {
                out.push_str(&format!(" (drill {}", drill.size.x));
            }
            if drill.offset.x != 0.0 || drill.offset.y != 0.0 {
                out.push_str(&format!(" (offset {} {})", drill.offset.x, drill.offset.y));
            }
            out.push(')');
        }
        out.push_str(" (layers");
        for layer in &pad.layers {
            out.push_str(&format!(" {}", lib_text(layer)));
        }
        out.push(')');
        if let Some(ratio) = pad.roundrect_ratio {
            out.push_str(&format!(" (roundrect_rratio {ratio})"));
        }
        out.push_str(")\n");
    }
    for graphic in &footprint.graphics {
        out.push_str(&format!("  {}\n", lib_graphic(graphic, false)));
    }
    if let Some(model) = footprint
        .model
        .as_ref()
        .filter(|m| model_source_is_current(m))
    {
        append_indented_source(&mut out, &model.raw_source, "  ");
    } else if let Some(model) = &footprint.model {
        let triple = |v: &[f64; 3]| format!("(xyz {} {} {})", v[0], v[1], v[2]);
        out.push_str(&format!(
            "  (model {} (offset {}) (scale {}) (rotate {}))\n",
            lib_text(&model.path),
            triple(&model.offset),
            triple(&model.scale),
            triple(&model.rotate)
        ));
    }
    if let Some(rules) = &footprint.rules {
        if let Some(value) = rules.clearance {
            out.push_str(&format!("  (clearance {value})\n"));
        }
        if let Some(value) = rules.mask_margin {
            out.push_str(&format!("  (solder_mask_margin {value})\n"));
        }
        if let Some(value) = rules.paste_margin {
            out.push_str(&format!("  (solder_paste_margin {value})\n"));
        }
        for area in &rules.keepouts {
            out.push_str(&keepout_node(area, &area.layers, &area.outline));
        }
    }
    append_retained_nodes(&mut out, &footprint.retained, "  ");
    out.push_str("  (embedded_fonts no)\n)\n");
    if out.len() as u64 > MAX_FILE_BYTES {
        return Err("footprint library text exceeds the file size limit".into());
    }
    Ok(out)
}

fn symbol_library_inner(
    symbol: &pcbcraft_library::SymbolDefinition,
    sibling_names: &[String],
) -> Result<String, String> {
    symbol
        .validate()
        .map_err(|e| format!("symbol is invalid: {e}"))?;
    let mut out = format!("  (symbol {}\n", lib_text(&symbol.name));
    if let Some(parent) = symbol.extends.as_deref()
        && !parent.is_empty()
        && parent != symbol.name.as_str()
        && sibling_names.iter().any(|n| n == parent)
    {
        out.push_str(&format!("    (extends {})\n", lib_text(parent)));
    }
    for (key, value) in [
        ("Reference", &symbol.reference),
        ("Value", &symbol.value),
        ("Description", &symbol.description),
        ("ki_keywords", &symbol.keywords),
        ("Footprint", &symbol.footprint),
    ] {
        if !value.is_empty() {
            out.push_str(&format!(
                "    (property \"{key}\" {} (at 0 0 0) (effects (font (size 1.27 1.27) (thickness 0.15))))\n",
                lib_text(value)
            ));
        }
    }
    let mut units: std::collections::BTreeSet<(u32, u32)> =
        symbol.pins.iter().map(|p| (p.unit, p.body_style)).collect();
    units.extend(symbol.graphics.iter().map(|g| (g.unit, g.body_style)));
    for (unit, body_style) in units {
        out.push_str(&format!(
            "    (symbol {}\n",
            lib_text(&format!("{}_{}_{}", symbol.name, unit, body_style))
        ));
        for pin in symbol
            .pins
            .iter()
            .filter(|p| p.unit == unit && p.body_style == body_style)
        {
            let mut pin_line = format!(
                "      (pin {} {} (at {} {} {}) (length {}) (name {}) (number {})",
                lib_token(&pin.electrical_type, "passive"),
                lib_token(&pin.graphical_style, "line"),
                pin.position.x,
                -pin.position.y,
                pin.angle,
                pin.length,
                lib_text(&pin.name),
                lib_text(&pin.number)
            );
            if !pin.visible {
                pin_line.push_str(" (hide yes)");
            }
            pin_line.push_str(")\n");
            out.push_str(&pin_line);
        }
        for graphic in symbol
            .graphics
            .iter()
            .filter(|g| g.unit == unit && g.body_style == body_style)
        {
            out.push_str(&format!(
                "      {}\n",
                lib_graphic(&graphic.primitive, true)
            ));
        }
        out.push_str("    )\n");
    }
    append_retained_nodes(&mut out, &symbol.retained, "    ");
    out.push_str("  )\n");
    Ok(out)
}

/// Format one symbol definition as a symbol library text file. Pins and
/// artwork regroup into unit/body sub-symbols and the stored y-up drawing
/// coordinates mirror back to the file frame; the result re-parses to the
/// same pins and artwork.
pub fn symbol_library_text(symbol: &pcbcraft_library::SymbolDefinition) -> Result<String, String> {
    let mut out = String::from("(kicad_symbol_lib (version 20260206) (generator pcbcraft)\n");
    out.push_str(&symbol_library_inner(symbol, &[])?);
    out.push_str(")\n");
    if out.len() as u64 > MAX_FILE_BYTES {
        return Err("symbol library text exceeds the file size limit".into());
    }
    Ok(out)
}

/// Write several symbol definitions into one symbol library file.
pub fn symbols_library_file_text(
    symbols: &[pcbcraft_library::SymbolDefinition],
) -> Result<String, String> {
    if symbols.is_empty() {
        return Err("no symbols to export".into());
    }
    if symbols.len() > 64 {
        return Err("symbol export lists at most 64 names".into());
    }
    let mut names = BTreeSet::new();
    for symbol in symbols {
        if !names.insert(&symbol.name) {
            return Err("duplicate symbol name in export list".into());
        }
    }
    let mut sorted = symbols.to_vec();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    let all_names: Vec<String> = sorted.iter().map(|s| s.name.clone()).collect();
    let mut out = String::from("(kicad_symbol_lib (version 20260206) (generator pcbcraft)\n");
    for symbol in &sorted {
        out.push_str(&symbol_library_inner(symbol, &all_names)?);
    }
    out.push_str(")\n");
    if out.len() as u64 > MAX_FILE_BYTES {
        return Err("symbol library text exceeds the file size limit".into());
    }
    Ok(out)
}

/// Build project-library symbol or footprint exports as named byte blobs for download.
pub fn library_export_downloads(
    library: &ProjectLibrary,
    kind: &str,
    path: &Path,
    names: &[String],
) -> Result<Vec<(String, Vec<u8>)>, String> {
    library.validate()?;
    if names.is_empty() || names.len() > 64 {
        return Err("export needs 1 to 64 library names".into());
    }
    let mut seen = BTreeSet::new();
    for name in names {
        if name.is_empty() || name.len() > 128 || !seen.insert(name.as_str()) {
            return Err("export names must be unique and 1 to 128 bytes".into());
        }
    }
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("path must not contain ..".into());
    }
    match kind {
        "symbol" => {
            if path.extension().and_then(|e| e.to_str()) != Some("kicad_sym") {
                return Err("path must end in .kicad_sym".into());
            }
            let mut symbols = Vec::with_capacity(names.len());
            for name in names {
                let item = library
                    .symbols
                    .iter()
                    .find(|s| s.name == *name)
                    .ok_or_else(|| format!("unknown project-library symbol: {name}"))?;
                symbols.push(item.clone());
            }
            symbols.sort_by(|a, b| a.name.cmp(&b.name));
            let text = if symbols.len() == 1 {
                symbol_library_text(&symbols[0])?
            } else {
                symbols_library_file_text(&symbols)?
            };
            let file = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
                .ok_or_else(|| "path must name a file".to_string())?;
            Ok(vec![(file, text.into_bytes())])
        }
        "footprint" => {
            if names.len() == 1 && path.extension().and_then(|e| e.to_str()) == Some("kicad_mod") {
                let name = &names[0];
                let item = library
                    .footprints
                    .iter()
                    .find(|f| f.name == *name)
                    .ok_or_else(|| format!("unknown project-library footprint: {name}"))?;
                let text = footprint_library_text(item)?;
                let file = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(str::to_string)
                    .ok_or_else(|| "path must name a file".to_string())?;
                return Ok(vec![(file, text.into_bytes())]);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if path.exists() && !path.is_dir() {
                return Err(
                    "footprint export needs a folder path unless writing one .kicad_mod file"
                        .into(),
                );
            }
            let mut files = Vec::with_capacity(names.len());
            for name in names {
                let item = library
                    .footprints
                    .iter()
                    .find(|f| f.name == *name)
                    .ok_or_else(|| format!("unknown project-library footprint: {name}"))?;
                let text = footprint_library_text(item)?;
                files.push((format!("{name}.kicad_mod"), text.into_bytes()));
            }
            Ok(files)
        }
        _ => Err("export kind must be symbol or footprint".into()),
    }
}

/// Write project-library symbols or footprints to library text on disk.
#[cfg(not(target_arch = "wasm32"))]
pub fn export_library_definitions(
    library: &ProjectLibrary,
    kind: &str,
    path: &Path,
    names: &[String],
) -> Result<serde_json::Value, String> {
    let downloads = library_export_downloads(library, kind, path, names)?;
    match kind {
        "symbol" => {
            let [(file, bytes)] = downloads.as_slice() else {
                return Err("symbol export produces one file".into());
            };
            atomic_write(path, bytes)?;
            Ok(serde_json::json!({"path": path.to_string_lossy(), "files": [file]}))
        }
        "footprint" => {
            if names.len() == 1 && path.extension().and_then(|e| e.to_str()) == Some("kicad_mod") {
                let [(file, bytes)] = downloads.as_slice() else {
                    return Err("footprint export produces one file".into());
                };
                atomic_write(path, bytes)?;
                return Ok(serde_json::json!({"path": path.to_string_lossy(), "files": [file]}));
            }
            std::fs::create_dir_all(path).map_err(|e| e.to_string())?;
            let mut names_out = Vec::with_capacity(downloads.len());
            for (file, bytes) in downloads {
                atomic_write(&path.join(&file), &bytes)?;
                names_out.push(file);
            }
            Ok(serde_json::json!({"path": path.to_string_lossy(), "files": names_out}))
        }
        _ => Err("export kind must be symbol or footprint".into()),
    }
}

/// Refuses in the browser; project hosts download through `library_export_downloads` instead.
#[cfg(target_arch = "wasm32")]
pub fn export_library_definitions(
    _library: &ProjectLibrary,
    _kind: &str,
    _path: &Path,
    _names: &[String],
) -> Result<serde_json::Value, String> {
    Err("this export cannot be used in the browser yet".into())
}

/// Render one library footprint as a standalone SVG preview: copper pads
/// with their holes, courtyard and other artwork, pad numbers, all in
/// millimetre coordinates drawn y-up so the view matches the board.
pub fn footprint_svg(footprint: &pcbcraft_library::FootprintDefinition) -> Result<String, String> {
    footprint
        .validate()
        .map_err(|e| format!("footprint is invalid: {e}"))?;
    let mut body = String::new();
    let mut box_min = Point::new(-1.0, -1.0);
    let mut box_max = Point::new(1.0, 1.0);
    let mut grow = |p: Point| {
        box_min.x = box_min.x.min(p.x);
        box_min.y = box_min.y.min(p.y);
        box_max.x = box_max.x.max(p.x);
        box_max.y = box_max.y.max(p.y);
    };
    for g in &footprint.graphics {
        lib_svg_graphic(g, &mut body, &mut grow);
    }
    for pad in &footprint.pads {
        let hx = pad.size.x / 2.0;
        let hy = pad.size.y / 2.0;
        let spin = |p: Point| pad.position.offset(p.rotate(-pad.rotation));
        let radius = match pad.shape.as_str() {
            "circle" | "oval" => hx.min(hy),
            "roundrect" => pad.size.x.min(pad.size.y) * pad.roundrect_ratio.unwrap_or(0.0),
            _ => 0.0,
        };
        if pad.shape == "circle" {
            grow(Point::new(
                pad.position.x + hx.max(hy),
                pad.position.y + hx.max(hy),
            ));
            grow(Point::new(
                pad.position.x - hx.max(hy),
                pad.position.y - hx.max(hy),
            ));
            body.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#b87333\"/>\n",
                svg_num(pad.position.x),
                svg_num(pad.position.y),
                svg_num(hx.max(hy))
            ));
        } else if radius <= 1e-9 {
            for corner in [
                Point::new(-hx, -hy),
                Point::new(hx, -hy),
                Point::new(hx, hy),
                Point::new(-hx, hy),
            ] {
                grow(spin(corner));
            }
            body.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"#b87333\" transform=\"rotate({} {} {})\"/>\n",
                svg_num(-hx),
                svg_num(-hy),
                svg_num(pad.size.x),
                svg_num(pad.size.y),
                svg_num(pad.rotation),
                svg_num(pad.position.x),
                svg_num(pad.position.y)
            ));
        } else {
            let mut points = Vec::new();
            for (x, y, start) in [
                (hx - radius, hy - radius, 0.0),
                (-hx + radius, hy - radius, 90.0),
                (-hx + radius, -hy + radius, 180.0),
                (hx - radius, -hy + radius, 270.0),
            ] {
                for i in 0..=16 {
                    let angle = (start + f64::from(i) * 90.0 / 16.0).to_radians();
                    points.push(spin(Point::new(
                        x + radius * angle.cos(),
                        y + radius * angle.sin(),
                    )));
                }
            }
            for p in &points {
                grow(*p);
            }
            let outline = points
                .iter()
                .map(|p| format!("{},{}", svg_num(p.x), svg_num(p.y)))
                .collect::<Vec<_>>()
                .join(" ");
            body.push_str(&format!(
                "<polygon points=\"{outline}\" fill=\"#b87333\"/>\n"
            ));
        }
        if let Some(drill) = &pad.drill {
            let dr = (drill.size.x.max(drill.size.y)) / 2.0;
            let center = pad.position.offset(drill.offset.rotate(-pad.rotation));
            grow(Point::new(center.x + dr, center.y + dr));
            grow(Point::new(center.x - dr, center.y - dr));
            if drill.size.x != drill.size.y {
                let along = Point::new(drill.size.x.max(drill.size.y) / 2.0 - dr, 0.0)
                    .rotate(-pad.rotation);
                body.push_str(&format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"#202020\" stroke-width=\"{}\" stroke-linecap=\"round\"/>\n",
                    svg_num(center.x - along.x),
                    svg_num(center.y - along.y),
                    svg_num(center.x + along.x),
                    svg_num(center.y + along.y),
                    svg_num(dr * 2.0)
                ));
            } else {
                body.push_str(&format!(
                    "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"#202020\"/>\n",
                    svg_num(center.x),
                    svg_num(center.y),
                    svg_num(dr)
                ));
            }
        }
        if !pad.number.is_empty() {
            body.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" text-anchor=\"middle\" fill=\"#202020\">{}</text>\n",
                svg_num(pad.position.x),
                svg_num(pad.position.y),
                svg_num(hx.min(hy).clamp(0.3, 1.0) * 1.2),
                lib_svg_escape(&pad.number)
            ));
        }
    }
    Ok(svg_document(&footprint.name, box_min, box_max, body))
}

fn symbol_pin_svg(
    pin: &pcbcraft_library::SymbolPin,
    body: &mut String,
    grow: &mut impl FnMut(Point),
) {
    grow(pin.position);
    let end = pin.stem_end();
    grow(end);
    if pin.visible {
        body.push_str(&format!(
            "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-width=\"0.25\"/>\n",
            svg_num(pin.position.x),
            svg_num(pin.position.y),
            svg_num(end.x),
            svg_num(end.y)
        ));
        for (center, radius) in pin.decoration_bubbles() {
            grow(center);
            grow(center.offset(Point::new(radius, radius)));
            grow(center.offset(Point::new(-radius, -radius)));
            body.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.12\"/>\n",
                svg_num(center.x),
                svg_num(center.y),
                svg_num(radius)
            ));
        }
        for path in pin.decoration_paths() {
            for p in &path {
                grow(*p);
            }
            if path.len() >= 3 {
                let coords = path
                    .iter()
                    .map(|p| format!("{},{}", svg_num(p.x), svg_num(p.y)))
                    .collect::<Vec<_>>()
                    .join(" ");
                body.push_str(&format!(
                    "<polygon points=\"{coords}\" fill=\"none\" stroke=\"black\" stroke-width=\"0.12\"/>\n"
                ));
            } else if path.len() == 2 {
                body.push_str(&format!(
                    "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-width=\"0.12\"/>\n",
                    svg_num(path[0].x),
                    svg_num(path[0].y),
                    svg_num(path[1].x),
                    svg_num(path[1].y)
                ));
            }
        }
    }
    body.push_str(&format!(
        "<text x=\"{}\" y=\"{}\" font-size=\"0.8\" text-anchor=\"middle\" fill=\"black\">{}</text>\n",
        svg_num(pin.position.x),
        svg_num(pin.position.y),
        lib_svg_escape(&pin.number)
    ));
}

fn schematic_pin_decorations_png(
    image: &mut image::RgbImage,
    pin: &pcbcraft_library::SymbolPin,
    map: &impl Fn(Point) -> Point,
) {
    let ink = [219, 231, 242];
    for (center, radius) in pin.decoration_bubbles() {
        let center_px = map(center);
        let edge_px = map(center.offset(Point::new(radius, 0.0)));
        disk(image, center_px, center_px.distance(edge_px), ink);
    }
    for path in pin.decoration_paths() {
        if path.len() >= 3 {
            let points: Vec<Point> = path.iter().map(|p| map(*p)).collect();
            fill_polygon(image, &points, ink);
            for pair in points.windows(2) {
                if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
                    line(image, *a, *b, 0.35, ink);
                }
            }
            if let (Some(first), Some(last)) = (points.first(), points.last()) {
                line(image, *last, *first, 0.35, ink);
            }
        } else if path.len() == 2 {
            line(image, map(path[0]), map(path[1]), 0.35, ink);
        }
    }
}

/// Render one library symbol as a standalone SVG preview: body and unit
/// artwork with pin lines and pin numbers, in millimetre coordinates drawn
/// y-up like the schematic sheet.
pub fn symbol_svg(symbol: &pcbcraft_library::SymbolDefinition) -> Result<String, String> {
    if symbol.name.trim().is_empty() {
        return Err("symbol is missing a name".into());
    }
    let mut body = String::new();
    let mut box_min = Point::new(-1.0, -1.0);
    let mut box_max = Point::new(1.0, 1.0);
    let mut grow = |p: Point| {
        box_min.x = box_min.x.min(p.x);
        box_min.y = box_min.y.min(p.y);
        box_max.x = box_max.x.max(p.x);
        box_max.y = box_max.y.max(p.y);
    };
    for g in symbol.graphics.iter().filter(|g| g.body_style <= 1) {
        lib_svg_graphic(&g.primitive, &mut body, &mut grow);
    }
    for pin in symbol.pins.iter().filter(|pin| pin.body_style <= 1) {
        symbol_pin_svg(pin, &mut body, &mut grow);
    }
    Ok(svg_document(&symbol.name, box_min, box_max, body))
}

fn svg_num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    let r = if r == 0.0 { 0.0 } else { r };
    r.to_string()
}

fn lib_svg_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn lib_svg_graphic(g: &pcbcraft_library::Graphic, body: &mut String, grow: &mut impl FnMut(Point)) {
    match g {
        pcbcraft_library::Graphic::Line {
            start, end, width, ..
        } => {
            grow(*start);
            grow(*end);
            body.push_str(&format!(
                "<line x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke=\"black\" stroke-width=\"{}\"/>\n",
                svg_num(start.x),
                svg_num(start.y),
                svg_num(end.x),
                svg_num(end.y),
                svg_num(width.max(0.12))
            ));
        }
        pcbcraft_library::Graphic::Rectangle {
            start,
            end,
            width,
            fill,
            ..
        } => {
            grow(*start);
            grow(*end);
            body.push_str(&format!(
                "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\" fill=\"{}\" stroke=\"black\" stroke-width=\"{}\"/>\n",
                svg_num(start.x.min(end.x)),
                svg_num(start.y.min(end.y)),
                svg_num((end.x - start.x).abs()),
                svg_num((end.y - start.y).abs()),
                svg_fill(fill),
                svg_num(width.max(0.12))
            ));
        }
        pcbcraft_library::Graphic::Circle {
            center,
            radius,
            width,
            fill,
            ..
        } => {
            grow(Point::new(center.x + radius, center.y + radius));
            grow(Point::new(center.x - radius, center.y - radius));
            body.push_str(&format!(
                "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" fill=\"{}\" stroke=\"black\" stroke-width=\"{}\"/>\n",
                svg_num(center.x),
                svg_num(center.y),
                svg_num(*radius),
                svg_fill(fill),
                svg_num(width.max(0.12))
            ));
        }
        pcbcraft_library::Graphic::Arc {
            start,
            mid,
            end,
            width,
            ..
        } => {
            grow(*start);
            grow(*mid);
            grow(*end);
            let (center, radius) = match svg_arc_center(start, mid, end) {
                Some(v) => v,
                None => return,
            };
            let sweep = if lib_svg_arc_ccw(&center, start, mid, end) {
                1
            } else {
                0
            };
            body.push_str(&format!(
                "<path d=\"M {},{} A {},{} 0 0 {},{} {}\" fill=\"none\" stroke=\"black\" stroke-width=\"{}\"/>\n",
                svg_num(start.x),
                svg_num(start.y),
                svg_num(radius),
                svg_num(radius),
                sweep,
                svg_num(end.x),
                svg_num(end.y),
                svg_num(width.max(0.12))
            ));
        }
        pcbcraft_library::Graphic::Polyline {
            points,
            width,
            fill,
            ..
        } => {
            if points.len() < 2 {
                return;
            }
            for p in points {
                grow(*p);
            }
            let list = points
                .iter()
                .map(|p| format!("{},{}", svg_num(p.x), svg_num(p.y)))
                .collect::<Vec<_>>()
                .join(" ");
            body.push_str(&format!(
                "<polyline points=\"{list}\" fill=\"{}\" stroke=\"black\" stroke-width=\"{}\"/>\n",
                svg_fill(fill),
                svg_num(width.max(0.12))
            ));
        }
        pcbcraft_library::Graphic::Text {
            position,
            text,
            size,
            ..
        } => {
            grow(*position);
            body.push_str(&format!(
                "<text x=\"{}\" y=\"{}\" font-size=\"{}\" fill=\"black\">{}</text>\n",
                svg_num(position.x),
                svg_num(position.y),
                svg_num(size.x.max(0.5)),
                lib_svg_escape(text)
            ));
        }
    }
}

fn svg_fill(fill: &str) -> &'static str {
    if fill.is_empty() || fill.eq_ignore_ascii_case("none") || fill.eq_ignore_ascii_case("solid") {
        "none"
    } else {
        "black"
    }
}

fn svg_arc_center(start: &Point, mid: &Point, end: &Point) -> Option<(Point, f64)> {
    let d =
        2.0 * (start.x * (mid.y - end.y) + mid.x * (end.y - start.y) + end.x * (start.y - mid.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let start2 = start.x * start.x + start.y * start.y;
    let mid2 = mid.x * mid.x + mid.y * mid.y;
    let end2 = end.x * end.x + end.y * end.y;
    let ux = (start2 * (mid.y - end.y) + mid2 * (end.y - start.y) + end2 * (start.y - mid.y)) / d;
    let uy = (start2 * (end.x - mid.x) + mid2 * (start.x - end.x) + end2 * (mid.x - start.x)) / d;
    let center = Point::new(ux, uy);
    let radius = ((center.x - start.x).powi(2) + (center.y - start.y).powi(2)).sqrt();
    Some((center, radius))
}

fn lib_svg_arc_ccw(center: &Point, start: &Point, mid: &Point, end: &Point) -> bool {
    let cross = |a: &Point, b: &Point| {
        (a.x - center.x) * (b.y - center.y) - (a.y - center.y) * (b.x - center.x)
    };
    let quarter = |a: &Point, b: &Point| {
        let dot = (a.x - center.x) * (b.x - center.x) + (a.y - center.y) * (b.y - center.y);
        cross(a, b) >= 0.0 && dot >= 0.0
    };
    if quarter(start, mid) {
        cross(start, mid) >= 0.0
    } else if quarter(mid, end) {
        cross(mid, end) >= 0.0
    } else {
        cross(start, end) >= 0.0
    }
}

fn svg_document(name: &str, box_min: Point, box_max: Point, body: String) -> String {
    let margin = 1.0;
    let width = (box_max.x - box_min.x + 2.0 * margin) * 10.0;
    let height = (box_max.y - box_min.y + 2.0 * margin) * 10.0;
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{}mm\" height=\"{}mm\" viewBox=\"{} {} {} {}\">\n<title>{}</title>\n<g transform=\"scale(1,-1)\">\n{body}</g>\n</svg>\n",
        svg_num(width),
        svg_num(height),
        svg_num((box_min.x - margin) * 10.0),
        svg_num(-(box_max.y + margin) * 10.0),
        svg_num(width),
        svg_num(height),
        lib_svg_escape(name)
    )
}

/// Designator references that appear on the bill of materials for one variant.
pub fn bom_references(p: &Project, variant: Option<&str>) -> Result<BTreeSet<String>, String> {
    p.validate()?;
    let variant = match variant.map(str::trim) {
        None | Some("") => None,
        Some(name) => Some(
            p.variants
                .iter()
                .find(|v| v.name == name)
                .ok_or_else(|| format!("no variant named {name}"))?,
        ),
    };
    let mut refs = BTreeSet::new();
    for c in &p.components {
        if !c.in_bom() || variant.is_some_and(|v| v.dnp.contains(&c.id)) {
            continue;
        }
        refs.insert(c.reference.clone());
    }
    Ok(refs)
}

/// Export one library footprint as a STEP solid: the pad extent extruded from
/// the pad plane (z = 0) upward by `height_mm`, in millimetres, Z up.
pub fn step_footprint_package(
    def: &pcbcraft_library::FootprintDefinition,
    height_mm: f64,
) -> Result<String, String> {
    def.validate()
        .map_err(|e| format!("The footprint could not be exported: {e}"))?;
    let height = height_mm.clamp(0.05, 100.0);
    let ring = footprint_package_ring(def)
        .ok_or_else(|| "The footprint has no pads, so it has nothing to extrude.".to_string())?;
    let mut doc = StepDoc::new();
    doc.add("PRODUCT('PACKAGE','pcbcraft footprint','',('Mechanical Design'))")?;
    doc.add("PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#1,.NOT_KNOWN.)")?;
    doc.add("PRODUCT_CONTEXT('',#1,'mechanical')")?;
    doc.add("PRODUCT_DEFINITION('design','',#2,#3)")?;
    doc.add("PRODUCT_DEFINITION_SHAPE('','',#4)")?;
    let shape = doc.add("SHAPE_REPRESENTATION('package',(#14,#15),#7)")?;
    doc.add("(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#11))GLOBAL_UNIT_ASSIGNED_CONTEXT((#8,#9,#10))REPRESENTATION_CONTEXT('','',''))")?;
    doc.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.)LENGTH_MEASURE())")?;
    doc.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))")?;
    doc.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_MEASURE())")?;
    doc.add("UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(0.001),#8,'distance_accuracy_value','confusion accuracy')")?;
    let origin = doc.point((0.0, 0.0, 0.0))?;
    let axis = doc.direction((0.0, 0.0, 1.0))?;
    let reference = doc.direction((1.0, 0.0, 0.0))?;
    let base = doc.add(&format!(
        "AXIS2_PLACEMENT_3D('',#{origin},#{axis},#{reference})"
    ))?;
    doc.add("SHAPE_DEFINITION_REPRESENTATION(#5,#6)")?;
    let mut items = vec![base];
    let faces = doc.prism_between(&ring, 0.0, height, false)?;
    if faces.is_empty() {
        return Err("The footprint outline could not be turned into a solid.".into());
    }
    // Loose faces are not a solid: readers look for a shell inside a manifold brep.
    let listed: Vec<String> = faces.iter().map(|i| format!("#{i}")).collect();
    let shell = doc.add(&format!("CLOSED_SHELL('',({}))", listed.join(",")))?;
    items.push(doc.add(&format!("MANIFOLD_SOLID_BREP('package',#{shell})"))?);
    let listed: Vec<String> = items.iter().map(|i| format!("#{i}")).collect();
    doc.set(
        shape,
        &format!("SHAPE_REPRESENTATION('package',({}),#7)", listed.join(",")),
    );
    let mut out = String::new();
    out.push_str("ISO-10303-21;\nHEADER;\n");
    out.push_str("FILE_DESCRIPTION(('pcbcraft footprint export'),'2;1');\n");
    out.push_str("FILE_NAME('package.step','','','(pcbcraft)','pcbcraft','pcbcraft','');\n");
    out.push_str("FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\n");
    out.push_str("ENDSEC;\nDATA;\n");
    for line in &doc.lines {
        out.push_str(line);
        out.push('\n');
    }
    out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
    Ok(out)
}

fn footprint_package_ring(def: &pcbcraft_library::FootprintDefinition) -> Option<Vec<Point>> {
    if def.pads.is_empty() {
        return None;
    }
    let mut lo = def.pads[0].position;
    let mut hi = lo;
    for pad in &def.pads {
        let hw = pad.size.x / 2.0;
        let hh = pad.size.y / 2.0;
        lo = Point::new(lo.x.min(pad.position.x - hw), lo.y.min(pad.position.y - hh));
        hi = Point::new(hi.x.max(pad.position.x + hw), hi.y.max(pad.position.y + hh));
    }
    ((hi.x - lo.x) > 1e-6 && (hi.y - lo.y) > 1e-6).then(|| {
        vec![
            Point::new(lo.x, lo.y),
            Point::new(hi.x, lo.y),
            Point::new(hi.x, hi.y),
            Point::new(lo.x, hi.y),
        ]
    })
}

/// Build a stored (uncompressed) ZIP file from named byte entries.
fn zip_bytes(entries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut zip: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    let mut offset = 0u32;
    for (name, data) in entries {
        if name.len() > 255 {
            return Err("archive entry name is too long".into());
        }
        let crc = crc32(data);
        let mut local = Vec::new();
        local.extend_from_slice(b"PK\x03\x04");
        local.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        local.extend_from_slice(&crc.to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(data.len() as u32).to_le_bytes());
        local.extend_from_slice(&(name.len() as u16).to_le_bytes());
        local.extend_from_slice(&0u16.to_le_bytes());
        local.extend_from_slice(name.as_bytes());
        local.extend_from_slice(data);
        let mut dir = Vec::new();
        dir.extend_from_slice(b"PK\x01\x02");
        dir.extend_from_slice(&[20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        dir.extend_from_slice(&crc.to_le_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dir.extend_from_slice(&(data.len() as u32).to_le_bytes());
        dir.extend_from_slice(&(name.len() as u16).to_le_bytes());
        dir.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        dir.extend_from_slice(&offset.to_le_bytes());
        dir.extend_from_slice(name.as_bytes());
        zip.extend_from_slice(&local);
        central.extend_from_slice(&dir);
        offset += local.len() as u32;
    }
    let directory_start = zip.len() as u32;
    zip.extend_from_slice(&central);
    zip.extend_from_slice(b"PK\x05\x06");
    zip.extend_from_slice(&[0, 0, 0, 0]);
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(central.len() as u32).to_le_bytes());
    zip.extend_from_slice(&directory_start.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    Ok(zip)
}

#[cfg(test)]
mod tests {

    use super::*;
    #[test]
    fn examples_have_sound_schematic_wiring() -> Result<(), String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|e| e == "pcbcraft") {
                let project = load(&path)?;
                let breaks = pcbcraft_doc::schematic_wiring_breaks(&project);
                assert!(
                    breaks.is_empty(),
                    "{} should have no schematic wiring breaks: {breaks:?}",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("?")
                );
            }
        }
        Ok(())
    }

    #[test]
    fn design_block_round_trip_preserves_template_sheet() -> Result<(), String> {
        let mut project = Project::default();
        let sheet = 3;
        project.sheets.push(pcbcraft_doc::Sheet {
            id: sheet,
            name: "filter".into(),
            parent: Some(0),
            entry: None,
            interchange_uuid: Default::default(),
        });
        project.components.push(pcbcraft_doc::Component {
            id: 10,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            sheet,
            instance: None,
            prototype: None,
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
            sourcing: Default::default(),
        });
        let zip = design_block_zip(&project, sheet)?;
        let block = design_block_read(&zip)?;
        assert_eq!(block.sheet.name, "filter");
        assert_eq!(block.components.len(), 1);
        assert_eq!(block.components[0].reference, "R1");
        Ok(())
    }

    #[test]
    fn archive_round_trips_a_project_and_its_attached_files() -> Result<(), String> {
        let mut project = Project {
            library_table: Vec::new(),
            padstacks: Vec::new(),
            name: "Archive test".into(),
            ..Project::default()
        };
        project.files.push(pcbcraft_doc::EmbeddedFile {
            name: "notes.txt".into(),
            data: "hello from the archive".into(),
            encoding: String::new(),
        });
        let zip = archive_zip(&project)?;
        assert!(
            zip.starts_with(b"PK\x03\x04"),
            "a ZIP starts with a local header"
        );
        assert!(zip.windows(4).any(|w| w == b"PK\x05\x06"));
        assert_eq!(
            crc32(b"123456789"),
            0xcbf4_3926,
            "the CRC must match the value every unzip tool expects"
        );
        let back = archive_project(&zip)?;
        assert_eq!(back, project, "the archive must restore the exact design");
        assert!(archive_project(b"not a zip at all").is_err());
        let mut truncated = zip.clone();
        truncated.truncate(zip.len() - 30);
        assert!(archive_project(&truncated).is_err());
        let mut wrong = zip.clone();
        let at = wrong
            .windows(11)
            .position(|w| w == b"design.json")
            .ok_or("entry name missing")?;
        wrong[at] = b"x"[0];
        assert!(
            archive_project(&wrong).is_err(),
            "a renamed design is not found"
        );
        Ok(())
    }

    #[test]
    fn open_document_round_trips_a_native_project_file() -> Result<(), String> {
        let project = Project {
            name: "Bytes round trip".into(),
            ..Project::default()
        };
        let bytes = save_bytes(&project)?;
        let opened = open_document(&bytes, "demo.pcbcraft")?;
        match opened {
            OpenKind::Project(back) => assert_eq!(*back, project),
            _ => return Err("expected a native project file".into()),
        }
        Ok(())
    }

    #[test]
    fn open_document_reads_a_project_archive_zip() -> Result<(), String> {
        let project = Project {
            name: "Archive upload".into(),
            ..Project::default()
        };
        let zip = archive_zip(&project)?;
        let opened = open_document(&zip, "bundle.zip")?;
        match opened {
            OpenKind::Project(back) => assert_eq!(*back, project),
            _ => return Err("expected a project archive".into()),
        }
        Ok(())
    }

    #[test]
    fn collab_seq_is_written_only_for_cloud_saves_inside_a_room() -> Result<(), String> {
        let project = Project {
            collab_seq: Some(99),
            ..Project::default()
        };
        let outside = save_bytes_for_cloud(&project, false)?;
        let outside_text = String::from_utf8(outside).map_err(|e| e.to_string())?;
        if outside_text.contains("collab_seq") {
            return Err("collab_seq must be omitted outside a room".into());
        }
        let inside = save_bytes_for_cloud(&project, true)?;
        let inside_text = String::from_utf8(inside).map_err(|e| e.to_string())?;
        if !inside_text.contains("\"collab_seq\": 99") {
            return Err("collab_seq must be kept for in-room cloud saves".into());
        }
        Ok(())
    }

    #[test]
    fn save_bytes_matches_save_on_disk_for_sample_project() -> Result<(), String> {
        let project = Project::default();
        let bytes = save_bytes(&project)?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("sample.pcbcraft");
        save(&project, &path)?;
        let disk = read_bytes(&path)?;
        assert_eq!(bytes, disk);
        Ok(())
    }

    #[test]
    fn zip_entries_round_trip_and_reject_oversize_input() -> Result<(), String> {
        let zip = zip_entries(&[
            ("bom.csv".into(), b"Comment,Designator\n".to_vec()),
            (
                "pcb-F.Cu.gbr".into(),
                b"%TF.FileFunction,Copper,L1,Top*%\n".to_vec(),
            ),
        ])?;
        assert!(zip.starts_with(b"PK\x03\x04"), "a stored ZIP");
        assert_eq!(
            zip_entries(&[
                ("bom.csv".into(), b"Comment,Designator\n".to_vec()),
                (
                    "pcb-F.Cu.gbr".into(),
                    b"%TF.FileFunction,Copper,L1,Top*%\n".to_vec()
                ),
            ])?,
            zip,
            "the same entries always produce the same bytes"
        );
        let text = String::from_utf8_lossy(&zip).into_owned();
        assert!(text.contains("bom.csv") && text.contains("pcb-F.Cu.gbr"));
        let long = "n".repeat(256);
        assert!(
            zip_entries(&[(long, vec![])]).is_err(),
            "a name past 255 bytes is refused, not truncated"
        );
        assert!(
            zip_entries(&[(String::new(), vec![])]).is_err(),
            "an empty name is refused"
        );
        assert!(
            zip_entries(&[
                ("a.txt".into(), b"1".to_vec()),
                ("a.txt".into(), b"2".to_vec()),
            ])
            .is_err(),
            "duplicate names are refused"
        );
        assert!(
            zip_entries(&[("files/../escape".into(), vec![])]).is_err(),
            "parent segments in a name are refused"
        );
        let many: Vec<(String, Vec<u8>)> =
            (0..65_536).map(|n| (format!("f{n}"), Vec::new())).collect();
        assert!(
            zip_entries(&many).is_err(),
            "more than 65535 entries is refused, not wrapped in the header"
        );
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn read_text_returns_the_file_contents() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pcbcraft-io-read-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("sample.txt");
        std::fs::write(&path, "line one\nline two").map_err(|e| e.to_string())?;
        assert_eq!(read_text(&path)?, "line one\nline two");
        let missing = dir.join("missing.txt");
        let err = read_text(&missing)
            .err()
            .ok_or("missing file should fail")?;
        assert!(
            err.contains("missing.txt"),
            "error should name the path: {err}"
        );
        let bad = dir.join("bad.bin");
        std::fs::write(&bad, [0xff, 0xfe]).map_err(|e| e.to_string())?;
        assert!(read_text(&bad).is_err(), "invalid UTF-8 is rejected");
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn oversized_non_ascii_temp_path(suffix: &str) -> Result<std::path::PathBuf, String> {
        let dir = std::env::temp_dir().join(format!(
            "pcbcraft-io-oversized-{suffix}-{}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Ok(dir.join("payload.txt"))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_oversized_file_with_split_multibyte(path: &Path) -> Result<(), String> {
        let mut bytes = vec![b'a'; MAX_FILE_BYTES as usize - 1];
        bytes.extend_from_slice(&[0xe2, 0x82, 0xac]);
        bytes.push(b'z');
        std::fs::write(path, &bytes).map_err(|e| e.to_string())?;
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn oversized_non_ascii_cut_returns_size_limit_not_utf8() -> Result<(), String> {
        let path = oversized_non_ascii_temp_path("limit")?;
        write_oversized_file_with_split_multibyte(&path)?;
        let err = read_text(&path).err().ok_or("oversized file should fail")?;
        assert_eq!(
            err, "project exceeds 8 MiB",
            "size limit must win over UTF-8 decode: {err}"
        );
        let parent = path
            .parent()
            .ok_or("temp path should have a parent directory")?;
        let _ = std::fs::remove_dir_all(parent);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn within_limit_invalid_utf8_still_returns_utf8_error() -> Result<(), String> {
        let path = oversized_non_ascii_temp_path("utf8")?;
        std::fs::write(&path, [0xff, 0xfe]).map_err(|e| e.to_string())?;
        let err = read_text(&path).err().ok_or("invalid UTF-8 should fail")?;
        assert_ne!(
            err, "project exceeds 8 MiB",
            "small invalid UTF-8 is not a size error: {err}"
        );
        let parent = path
            .parent()
            .ok_or("temp path should have a parent directory")?;
        let _ = std::fs::remove_dir_all(parent);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn oversized_multi_byte_across_cut_is_regression_covered() -> Result<(), String> {
        use std::io::Read;
        let path = oversized_non_ascii_temp_path("split")?;
        write_oversized_file_with_split_multibyte(&path)?;
        let file = std::fs::File::open(&path).map_err(|e| e.to_string())?;
        let mut probe = Vec::new();
        file.take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut probe)
            .map_err(|e| e.to_string())?;
        assert!(
            std::str::from_utf8(&probe).is_err(),
            "the limit-plus-one cut should split a multibyte character"
        );
        let err = read_text(&path)
            .err()
            .ok_or("oversized split multibyte file should fail")?;
        assert_eq!(err, "project exceeds 8 MiB", "got: {err}");
        let parent = path
            .parent()
            .ok_or("temp path should have a parent directory")?;
        let _ = std::fs::remove_dir_all(parent);
        Ok(())
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn read_bytes_round_trips_binary_data() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!("pcbcraft-io-bytes-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("payload.bin");
        let bytes: Vec<u8> = (0..=255).collect();
        std::fs::write(&path, &bytes).map_err(|e| e.to_string())?;
        assert_eq!(read_bytes(&path)?, bytes);
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[cfg(target_arch = "wasm32")]
    #[test]
    fn export_library_definitions_refuses_in_the_browser() -> Result<(), String> {
        use pcbcraft_engine::{Error, Session};
        use serde_json::json;
        let mut session = Session::default();
        session
            .execute(
                "library.footprint.generate",
                json!({
                    "family": "chip_2terminal",
                    "name": "R_browser_export",
                    "pitch": 1.0,
                    "pin_count": 2,
                    "body_x": 2.0,
                    "body_y": 1.25,
                    "body_z": 0.5
                }),
                None,
            )
            .map_err(|e: Error| e.to_string())?;
        let library = &session.project.library;
        let refused = export_library_definitions(
            library,
            "footprint",
            Path::new("R_browser_export.kicad_mod"),
            &[String::from("R_browser_export")],
        );
        assert!(
            refused.is_err(),
            "must not report success when nothing is handed to the host"
        );
        Ok(())
    }

    #[test]
    fn board_text_formats_a_label_with_its_variables() -> Result<(), String> {
        let mut p = Project::default();
        let plain = pcbcraft_doc::BoardText {
            id: 1,
            text: "GND pour".into(),
            position: Point::default(),
            rotation: 0.0,
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            component: None,
        };
        assert_eq!(board_text(&p, &plain), "GND pour");
        let mut c = pcbcraft_doc::component_template("resistor", 2, "R5".into(), Point::default())
            .ok_or("template missing")?;
        c.value = "10k".into();
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "R".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "R_0805".into(),
                description: String::new(),
                keywords: String::new(),
                pads: vec![],
                graphics: vec![],
                model: None,
                rules: None,
                raw_source: String::new(),
                unsupported: vec![],
                box_body: Default::default(),
                source: None,
                retained: Default::default(),
            },
        });
        c.fields.push(pcbcraft_doc::ComponentField {
            key: "MFG".into(),
            value: "Acme".into(),
        });
        p.components.push(c);
        let bound = pcbcraft_doc::BoardText {
            id: 2,
            text: "${REFERENCE} ${VALUE} ${FOOTPRINT} ${MFG}".into(),
            position: Point::default(),
            rotation: 0.0,
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            component: Some(2),
        };
        assert_eq!(
            board_text(&p, &bound),
            "R5 10k R_0805 Acme",
            "tokens expand from the bound component"
        );
        Ok(())
    }

    #[test]
    fn board_text_resolves_typed_sourcing_tokens_without_properties() -> Result<(), String> {
        let mut p = Project::default();
        let mut c = pcbcraft_doc::component_template("resistor", 2, "R5".into(), Point::default())
            .ok_or("template missing")?;
        c.sourcing.manufacturer = "Yageo".into();
        c.sourcing.mpn = "RC0603".into();
        p.components.push(c);
        let bound = pcbcraft_doc::BoardText {
            id: 2,
            text: "${Manufacturer} ${MPN}".into(),
            position: Point::default(),
            rotation: 0.0,
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            component: Some(2),
        };
        assert_eq!(
            board_text(&p, &bound),
            "Yageo RC0603",
            "export previews must expand typed sourcing tokens"
        );
        Ok(())
    }

    #[test]
    fn gerber_files_at_names_every_layer_file() -> Result<(), String> {
        let mut p = Project::default();
        p.board.width = 20.0;
        p.board.height = 15.0;
        p.validate()?;
        let stamp = "2024-06-01T12:00:00Z";
        let files = gerber_files_at(&p, stamp)?;
        assert!(files.contains_key("pcb-F.Cu.gbr"));
        assert!(files.contains_key("pcb-B.Cu.gbr"));
        assert!(files.contains_key("pcb-Edge.gbr"));
        let job = files
            .get("pcb-job.gbrjob")
            .ok_or("job file is part of the bundle")?;
        assert!(
            job.contains(stamp),
            "the job file records the pinned creation date"
        );
        for (name, body) in &files {
            if name.ends_with(".gbr") {
                assert!(
                    body.contains("%FSLAX") || body.contains("G04"),
                    "{name} looks like gerber"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn lib_fab_readme_text_matches_fab_export() -> Result<(), String> {
        let p = Project {
            name: "readme oracle".into(),
            ..Project::default()
        };
        p.validate()?;
        let names = vec!["pcb-F.Cu.gbr".into(), "pcb-B.Cu.gbr".into()];
        let from_lib = fab_readme_text(&p, &names, None)?;
        let from_export = fab_export::fab_readme_text(&p, &names, None)?;
        assert_eq!(from_lib, from_export);
        Ok(())
    }

    #[test]
    fn postscript_writes_a_printable_document_for_both_views() -> Result<(), String> {
        let mut project = Project::default();
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 101,
            net: 1,
            start: Point::new(5.0, 5.0),
            end: Point::new(40.0, 30.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(20.0, 20.0)),
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 102,
            net: 1,
            position: Point::new(40.0, 30.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 103,
            text: "GND (pour) 100%".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            component: None,
        });
        project.drawn_wires.push(pcbcraft_doc::DrawnWire {
            id: 104,
            net: None,
            points: vec![Point::new(10.0, 5.0), Point::new(20.0, 5.0)],
        });
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            ..Default::default()
        });
        project.labels.push(pcbcraft_doc::Label {
            id: 105,
            kind: "global".into(),
            net: 1,
            position: Point::new(10.0, 5.0),
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        project.validate()?;
        let pcb = postscript(&project, "pcb")?;
        assert!(
            pcb.starts_with("%!PS-Adobe-3.0\n%%Title: PCBCraft pcb view of Untitled circuit\n"),
            "the file opens as a PostScript document"
        );
        assert!(
            pcb.contains("%%BoundingBox: 0 0 792 612"),
            "the page box is declared for printers"
        );
        assert!(
            pcb.contains(" findfont") && pcb.contains(" Tj"),
            "text selects Helvetica rather than a PDF font resource"
        );
        assert!(
            pcb.contains(" m\n") && pcb.contains("\nS\n"),
            "copper paths are built and stroked"
        );
        assert!(
            pcb.ends_with("showpage\n%%EOF\n"),
            "the page is sent to the device"
        );
        let sch = postscript(&project, "schematic")?;
        assert!(
            sch.contains("%%Title: PCBCraft schematic view of"),
            "the schematic view draws too"
        );
        assert!(
            postscript(&project, "wrong").is_err(),
            "only the two known views can be drawn"
        );
        Ok(())
    }

    fn drilled_project() -> Project {
        let mut project = Project::default();
        project.board.width = 50.0;
        project.board.height = 30.0;
        project.nets.push(pcbcraft_doc::Net {
            id: 500,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 501,
            net: 500,
            position: Point::new(10.0, 10.0),
            diameter: 0.8,
            drill: 0.4,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 502,
            position: Point::new(5.0, 5.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 503,
            net: 500,
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
            width: 0.15,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project
    }
    #[test]
    fn report_summary_lists_limits_and_source_when_rules_are_set() -> Result<(), String> {
        let mut project = drilled_project();
        project.board.rules = Some(pcbcraft_doc::FabRules {
            preset: Some("Test House Standard".into()),
            source_url: Some("https://example.com/capabilities".into()),
            retrieved: Some("2026-10-29".into()),
            plating_allowance: Some(0.1),
            ..Default::default()
        });
        let text = report_text(&project)?;
        let block = text
            .split("MANUFACTURABILITY\n")
            .nth(1)
            .ok_or("no manufacturability block")?;
        for line in [
            "Board size: 50.000 x 30.000 mm",
            "Holes: 1 plated, 1 unplated, 0 slots",
            "Smallest finished drill: 0.400 mm",
            "Fabrication preset: Test House Standard",
            "Limits source: https://example.com/capabilities",
            "Limits retrieved: 2026-10-29",
            "Smallest via annular ring: 0.150 mm",
            "Smallest plated pad annular ring: none on this board",
            "Smallest track width: 0.150 mm",
        ] {
            assert!(
                block.lines().any(|l| l == line),
                "missing {line:?} in {block}"
            );
        }
        Ok(())
    }
    #[test]
    fn report_summary_omits_unknown_metrics_without_rules() -> Result<(), String> {
        let text = report_text(&drilled_project())?;
        let block = text
            .split("MANUFACTURABILITY\n")
            .nth(1)
            .ok_or("no manufacturability block")?;
        assert!(block.contains("Board size: 50.000 x 30.000 mm"));
        assert!(block.contains("Holes: 1 plated, 1 unplated, 0 slots"));
        assert!(block.contains("Smallest finished drill: 0.400 mm"));
        assert!(!block.contains("annular ring"));
        assert!(!block.contains("track width"));
        assert!(!block.contains("preset"));
        Ok(())
    }
    #[test]
    fn stats_text_counts_parts_nets_and_routing() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 500,
            name: "GND".into(),
            ..Default::default()
        });
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 600,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::new(20.0, 20.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(0.0, 0.0),
                    net: Some(500),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(2.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 601,
            net: 500,
            start: Point::new(0.0, 0.0),
            end: Point::new(30.0, 40.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 602,
            net: 500,
            position: Point::new(30.0, 40.0),
            diameter: 0.6,
            drill: 0.3,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.validate()?;
        let text = stats_text(&project)?;
        assert!(
            text.starts_with("# Board statistics for Untitled circuit\nKEY,VALUE\n"),
            "the sheet names the design and opens the counter table"
        );
        assert!(
            text.contains("components,1") && text.contains("nets,1") && text.contains("pins,2"),
            "part and net counters are listed"
        );
        assert!(
            text.contains("pins_connected_to_nets,1") && text.contains("pins_without_net,1"),
            "connected and floating pins are split honestly"
        );
        assert!(
            text.contains("track_length_mm,50.0"),
            "the 3-4-5 track is measured as 50 mm"
        );
        assert!(
            text.contains("drilled_holes_total,1"),
            "the via drill is counted once"
        );
        Ok(())
    }

    #[test]
    fn drill_chart_csv_counts_holes_per_plated_and_unplated_tool() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 500,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 501,
            net: 500,
            position: Point::new(10.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 502,
            net: 500,
            position: Point::new(20.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 503,
            position: Point::new(1.5, 1.5),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.machining = Some(pcbcraft_doc::MachiningNotes {
            edge_plating: None,
            drill_tolerance: Some(0.05),
            edge_tolerance: None,
        });
        project.validate()?;
        let text = drill_chart_csv(&project)?;
        assert!(
            text.starts_with("# Drill tool chart for Untitled circuit\n"),
            "the chart names the design"
        );
        assert!(
            text.contains("# Drill tolerance +/-0.050 mm"),
            "the recorded drill tolerance heads the sheet"
        );
        assert!(
            text.contains("T1,0.300,0.000,yes,2"),
            "the via drill is one plated tool with two hits"
        );
        assert!(
            text.contains("T2,3.200,0.000,no,1"),
            "the mounting hole is an unplated tool"
        );
        assert!(
            text.contains("TOTAL,,,,3"),
            "the total row counts every hit"
        );
        Ok(())
    }

    #[test]
    fn drill_chart_counts_slots_by_width_and_length() -> Result<(), String> {
        let mut project = Project::default();
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 510,
            position: Point::new(10.0, 10.0),
            diameter: 1.0,
            end: Some(Point::new(14.0, 10.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 511,
            position: Point::new(10.0, 20.0),
            diameter: 1.0,
            end: Some(Point::new(14.0, 20.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 512,
            position: Point::new(30.0, 10.0),
            diameter: 1.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let text = drill_chart_csv(&project)?;
        assert!(
            text.contains("T1,1.000,0.000,no,1"),
            "a round hole of the same width is its own tool: {text}"
        );
        assert!(
            text.contains("T2,1.000,4.000,no,2"),
            "both slots share one tool keyed by width and span: {text}"
        );
        assert!(text.contains("TOTAL,,,,3"), "every hit is counted: {text}");
        Ok(())
    }
    #[test]
    fn a_slotted_mounting_hole_writes_one_routed_span() -> Result<(), String> {
        let mut project = Project::default();
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 520,
            position: Point::new(10.0, 10.0),
            diameter: 1.0,
            end: Some(Point::new(14.0, 10.0)),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        let drill = &files["pcb-Rout.drl"];
        assert!(
            drill.contains("T01C1.000\n"),
            "the tool is the slot width: {drill}"
        );
        assert!(
            drill.contains("G00X10.000Y10.000\nM15\nG01X14.000Y10.000\nM16\n"),
            "one rout runs between the two centres: {drill}"
        );
        assert!(drill.ends_with("M30\n"));
        assert!(!drill.contains("G85"), "no G85 span survives: {drill}");
        assert!(
            !files["pcb-NPTH.drl"].contains("T01C1.000"),
            "the slot is not a round hole in the unplated file"
        );
        let map = &files["pcb-DrillMap.gbr"];
        assert!(
            map.contains("X10000000Y10000000D02*\nX14000000Y10000000D01*\n"),
            "the drill map draws the slot as a stroke from end to end: {map}"
        );
        Ok(())
    }
    #[test]
    fn stackup_text_lists_layer_notes_and_machining_tolerances() -> Result<(), String> {
        let mut project = Project::default();
        for (name, kind, thickness) in [
            ("F.Cu", "copper", 0.035),
            ("core", "core", 1.2),
            ("In1.Cu", "copper", 0.035),
            ("B.Cu", "copper", 0.035),
        ] {
            project.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: name.into(),
                kind: kind.into(),
                thickness,
                copper_role: None,
                ..Default::default()
            });
        }
        project.board.machining = Some(pcbcraft_doc::MachiningNotes {
            edge_plating: Some(true),
            drill_tolerance: Some(0.05),
            edge_tolerance: None,
        });
        let inner = pcbcraft_doc::Layer::from_index(1)?;
        project.set_copper_layer_plane_role(inner, "ground")?;
        project.validate()?;
        let text = stackup_text(&project)?;
        assert!(
            text.starts_with("Stackup report for Untitled circuit\n"),
            "the sheet names the design"
        );
        assert!(
            text.contains("F.Cu,copper,0.035") && text.contains("core,core,1.200"),
            "every recorded layer note is listed with its role and thickness"
        );
        assert!(
            text.contains("Total recorded thickness: 1.305 mm"),
            "the recorded layers are totalled"
        );
        assert!(
            text.contains("Inner copper plane roles:") && text.contains("In1.Cu,ground"),
            "recorded plane roles reach the stackup sheet"
        );
        assert!(
            text.contains("Edge plating: yes") && text.contains("Drill tolerance: +/- 0.050 mm"),
            "machining notes reach the fabrication sheet"
        );
        assert!(
            !text.contains("Edge tolerance"),
            "tolerances that were never recorded stay off the sheet"
        );
        let bare = stackup_text(&Project::default())?;
        assert!(
            bare.contains("(none recorded)"),
            "a board without layer notes says so"
        );
        Ok(())
    }

    #[test]
    fn hpgl_plot_writes_pen_moves_for_both_views() -> Result<(), String> {
        let mut project = real_library_project()?;
        project.nets.push(pcbcraft_doc::Net {
            id: 500,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 501,
            net: 500,
            start: Point::new(5.0, 5.0),
            end: Point::new(40.0, 30.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 502,
            net: 500,
            position: Point::new(12.0, 12.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.validate()?;
        let pcb = hpgl_plot(&project, "pcb")?;
        assert!(pcb.starts_with("IN;SP1;\n"), "the plotter is initialised");
        assert!(
            pcb.contains("PU") && pcb.contains(";PD"),
            "copper is drawn with pen-down polylines"
        );
        assert!(pcb.ends_with("PU;\n"), "the pen is lifted at the end");
        let sch = hpgl_plot(&project, "schematic")?;
        assert!(
            sch.contains("PU") && sch.contains(";PD"),
            "the schematic view plots too"
        );
        assert!(
            hpgl_plot(&project, "side").is_err(),
            "only the two known views can be plotted"
        );
        Ok(())
    }

    #[test]
    fn odb_package_holds_a_matrix_symbols_features_and_components_tree() -> Result<(), String> {
        let mut project = real_library_project()?;
        project.nets.push(pcbcraft_doc::Net {
            id: 500,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 501,
            net: 500,
            start: Point::new(5.0, 5.0),
            end: Point::new(40.0, 30.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 502,
            net: 500,
            position: Point::new(12.0, 12.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.validate()?;
        let package = odb_package(&project)?;
        assert!(
            package.starts_with(b"PK\x03\x04"),
            "the package is a ZIP file"
        );
        let text = String::from_utf8_lossy(&package).into_owned();
        assert!(
            text.contains("untitled_circuit/matrix/matrix"),
            "the job folder is named from the project"
        );
        assert!(
            text.contains("untitled_circuit/symbols/symbols")
                && text.contains("untitled_circuit/features/top")
                && text.contains("untitled_circuit/features/bottom")
                && text.contains("untitled_circuit/features/misc")
                && text.contains("untitled_circuit/components/top"),
            "the tree carries matrix, symbols, feature and component files"
        );
        assert!(
            text.contains(".Layer top GTL") && text.contains(".Layer bottom GBL"),
            "matrix row names match the copper feature paths"
        );
        assert!(
            text.contains(".Symbol C600") && text.contains(".EndSymbol"),
            "the via becomes a named circle symbol with a polygon boundary"
        );
        assert!(
            text.contains(".Symbol S"),
            "footprint pads become named rectangle symbols"
        );
        assert!(
            text.contains(".Line 0.300000"),
            "the track is written as a line feature with its width"
        );
        assert!(
            text.contains(".Component \"R1\"") && text.contains(".Feature \"1\""),
            "the placed resistor and its pad stack are listed"
        );
        Ok(())
    }

    /// Exports a board whose third copper layer has `name`, a spelling of the
    /// reserved outline folder, and checks that copper and outline stay apart.
    fn check_reserved_name_exports_apart_from_outline(name: &str) -> Result<(), String> {
        let mut project = four_layer_sig_gnd_fixture()?;
        for rec in &mut project.board.layer_records {
            if rec.name == "In2.Cu" {
                rec.name = name.into();
                break;
            }
        }
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 101,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            width: 0.35,
            layer: pcbcraft_doc::Layer::from_index(2)?,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        let package = odb_package(&project)?;
        validate_odb_package(&package)?;
        let names = stored_zip_entry_names(&package)?;
        let prefix = names[0]
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("ODB package has no job folder")?;
        let read = |path: &str| -> Result<String, String> {
            String::from_utf8(stored_zip_entry(&package, &format!("{prefix}/{path}"))?)
                .map_err(|_| format!("{path} is not UTF-8"))
        };
        let matrix = read("matrix/matrix")?;
        assert!(
            matrix.contains(".Layer misc_l3 SG 3 ") && matrix.contains(".Layer MISC GML 5 "),
            "the copper layer named {name} needs its own row beside the outline row: {matrix}"
        );
        assert!(
            read("features/misc_l3")?.contains(".Line 0.350000"),
            "the track on the layer named {name} is written in its own copper file"
        );
        let outline = read("features/misc")?;
        assert!(
            outline.contains("board outline and cutouts") && !outline.contains(".Line 0.350000"),
            "the outline file holds no copper from the layer named {name}"
        );
        Ok(())
    }

    fn four_layer_sig_gnd_fixture() -> Result<Project, String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: Some("signal".into()),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                copper_role: Some("plane".into()),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In2.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                copper_role: None,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: Some("signal".into()),
                ..Default::default()
            },
        ];
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 100,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(10.0, 0.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::from_index(1)?,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        Ok(project)
    }

    #[test]
    fn two_layer_gerber_keeps_pcb_f_cu_and_pcb_b_cu_filenames() -> Result<(), String> {
        let project = Project::default();
        project.validate()?;
        let files = gerber_files(&project)?;
        assert!(files.contains_key("pcb-F.Cu.gbr"));
        assert!(files.contains_key("pcb-B.Cu.gbr"));
        assert!(files.len() >= 2, "other fabrication layers still export");
        Ok(())
    }

    #[test]
    fn four_layer_gerber_emits_four_copper_files_with_file_function_attributes()
    -> Result<(), String> {
        let project = four_layer_sig_gnd_fixture()?;
        let files = gerber_files(&project)?;
        for key in [
            "pcb-F.Cu.gbr",
            "pcb-In1.Cu.gbr",
            "pcb-In2.Cu.gbr",
            "pcb-B.Cu.gbr",
        ] {
            assert!(files.contains_key(key), "missing copper plot {key}");
        }
        assert!(files["pcb-F.Cu.gbr"].contains("%TF.FileFunction,Copper,L1,Top*%"));
        assert!(files["pcb-In1.Cu.gbr"].contains("%TF.FileFunction,Copper,L2,Inr,Plane*%"));
        assert!(files["pcb-In2.Cu.gbr"].contains("%TF.FileFunction,Copper,L3,Inr,Signal*%"));
        assert!(files["pcb-B.Cu.gbr"].contains("%TF.FileFunction,Copper,L4,Bot*%"));
        assert!(
            files["pcb-In1.Cu.gbr"].contains("D01*"),
            "inner-layer track must land on its plot"
        );
        Ok(())
    }

    #[test]
    fn four_layer_odb_matrix_lists_copper_layers_in_stack_order() -> Result<(), String> {
        let project = four_layer_sig_gnd_fixture()?;
        let package = odb_package(&project)?;
        validate_odb_package(&package)?;
        let names = stored_zip_entry_names(&package)?;
        let prefix = names[0]
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("ODB package has no job folder")?;
        let matrix_path = format!("{prefix}/matrix/matrix");
        let matrix =
            String::from_utf8(stored_zip_entry(&package, &matrix_path).map_err(|e| e.to_string())?)
                .map_err(|_| "matrix file is not UTF-8".to_string())?;
        assert!(
            matrix.contains(".Layer f_cu GTL")
                && matrix.contains(".Layer in1_cu GP")
                && matrix.contains(".Layer in2_cu SG")
                && matrix.contains(".Layer b_cu GBL"),
            "matrix row names and types match each copper feature file"
        );
        let in1 = String::from_utf8(
            stored_zip_entry(&package, &format!("{prefix}/features/in1_cu"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|_| "in1_cu features are not UTF-8".to_string())?;
        assert!(
            in1.contains(".Line 0.250000"),
            "the inner plane track is written in the in1_cu feature file"
        );
        for other in ["f_cu", "in2_cu", "b_cu"] {
            let text = String::from_utf8(
                stored_zip_entry(&package, &format!("{prefix}/features/{other}"))
                    .map_err(|e| e.to_string())?,
            )
            .map_err(|_| format!("{other} features are not UTF-8"))?;
            assert!(
                !text.contains(".Line 0.250000"),
                "the inner plane track must only appear in the in1_cu feature file, not {other}"
            );
        }
        Ok(())
    }

    #[test]
    fn copper_layer_named_misc_exports_apart_from_the_outline() -> Result<(), String> {
        check_reserved_name_exports_apart_from_outline("misc")
    }

    #[test]
    fn three_copper_layers_with_slash_in_layer_name_odb_export_single_features_tree()
    -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "GND/PWR".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
        ];
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "NET1".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 100,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::from_index(1)?,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        let package = odb_package(&project)?;
        validate_odb_package(&package)?;
        let names = stored_zip_entry_names(&package)?;
        let prefix = names[0]
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("ODB package has no job folder")?;
        assert!(
            names
                .iter()
                .any(|n| n == &format!("{prefix}/features/gnd_pwr")),
            "inner slash layer must land in one features file, not a nested folder"
        );
        assert!(
            !names.iter().any(|n| n.contains("/features/gnd/pwr")),
            "slash in the layer name must not create nested feature folders"
        );
        let matrix_path = format!("{prefix}/matrix/matrix");
        let matrix =
            String::from_utf8(stored_zip_entry(&package, &matrix_path).map_err(|e| e.to_string())?)
                .map_err(|_| "matrix file is not UTF-8".to_string())?;
        assert!(
            matrix.contains(".Layer gnd_pwr GP") || matrix.contains(".Layer gnd_pwr SG"),
            "matrix row must use the same key as the features file"
        );
        Ok(())
    }

    #[test]
    fn copper_layer_named_misc_in_uppercase_exports_apart_from_the_outline() -> Result<(), String> {
        check_reserved_name_exports_apart_from_outline("MISC")
    }

    #[test]
    fn odb_export_refuses_two_copper_layers_that_share_a_features_key_after_rewrite()
    -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "a/b".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "a b".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
        ];
        project.validate()?;
        let err = odb_package(&project)
            .err()
            .ok_or("two rewritten layer names must not share one features key")?;
        assert!(
            err.contains("a b") || err.contains("a/b"),
            "refusal must name the layer: {err}"
        );
        Ok(())
    }

    #[test]
    fn four_layer_odb_package_passes_when_inner_copper_name_contains_spaces() -> Result<(), String>
    {
        let mut project = four_layer_sig_gnd_fixture()?;
        for rec in &mut project.board.layer_records {
            if rec.name == "In1.Cu" {
                rec.name = "Inner GND".into();
                break;
            }
        }
        project.validate()?;
        let package = odb_package(&project)?;
        validate_odb_package(&package)?;
        let names = stored_zip_entry_names(&package)?;
        let prefix = names[0]
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("ODB package has no job folder")?;
        let matrix_path = format!("{prefix}/matrix/matrix");
        let matrix =
            String::from_utf8(stored_zip_entry(&package, &matrix_path).map_err(|e| e.to_string())?)
                .map_err(|_| "matrix file is not UTF-8".to_string())?;
        assert!(
            matrix.contains(".Layer inner_gnd GP"),
            "matrix type token must stay one word when the layer name has spaces"
        );
        Ok(())
    }

    #[test]
    fn odb_package_places_back_mounted_surface_pads_on_bottom_copper_only() -> Result<(), String> {
        let smd_pad = pcbcraft_doc::Pad {
            number: "1".into(),
            offset: Point::new(0.0, 0.0),
            diameter: 1.0,
            net: None,
            castellated: None,
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                size: Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        };
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            id: 1,
            reference: "U1".into(),
            value: "part".into(),
            kind: "ic".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sheet: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(5.0, 5.0),
            rotation: 0.0,
            locked: None,
            side: Some(pcbcraft_doc::Layer::Back),
            pads: vec![smd_pad],
            preserved: Default::default(),
        });
        crate::test_support::embed_pad_geometry(&mut project);
        project.validate()?;
        let package = odb_package(&project)?;
        validate_odb_package(&package)?;
        let names = stored_zip_entry_names(&package)?;
        let prefix = names[0]
            .split('/')
            .next()
            .filter(|s| !s.is_empty())
            .ok_or("ODB package has no job folder")?;
        let top = String::from_utf8(
            stored_zip_entry(&package, &format!("{prefix}/features/top"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|_| "top copper features are not UTF-8")?;
        let bottom = String::from_utf8(
            stored_zip_entry(&package, &format!("{prefix}/features/bottom"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|_| "bottom copper features are not UTF-8")?;
        let comps_bottom = String::from_utf8(
            stored_zip_entry(&package, &format!("{prefix}/components/bottom"))
                .map_err(|e| e.to_string())?,
        )
        .map_err(|_| "bottom components file is not UTF-8")?;
        assert!(
            bottom.contains(".Symbol S1000x1000"),
            "the back-mounted pad lands in bottom copper features"
        );
        assert!(
            !top.contains(".Symbol S1000x1000"),
            "top copper must not plot a back-mounted surface pad"
        );
        assert!(
            comps_bottom.contains(".Component \"U1\""),
            "back-mounted parts list under components/bottom"
        );
        Ok(())
    }

    #[test]
    fn four_layer_ipc2581_lists_copper_layers_and_stackup_section() -> Result<(), String> {
        let project = four_layer_sig_gnd_fixture()?;
        let ipc = ipc2581_text(&project)?;
        validate_ipc2581_document(&ipc)?;
        for name in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"] {
            assert!(
                ipc.contains(&format!("<LayerRef name=\"{name}\"/>")),
                "content names copper layer {name}"
            );
        }
        assert!(ipc.contains("<Stackup name=\"primary\""));
        assert!(ipc.contains("<LayerFeature layerRef=\"In1.Cu\">"));
        Ok(())
    }

    #[test]
    fn stackup_text_includes_position_and_kind_for_each_copper_row() -> Result<(), String> {
        let project = four_layer_sig_gnd_fixture()?;
        let stackup = stackup_text(&project)?;
        assert!(stackup.contains("POSITION,LABEL,NAME,GERBER_FUNCTION"));
        assert!(stackup.contains("2,Inner 1,In1.Cu,\"Copper,L2,Inr,Plane\""));
        assert!(stackup.contains("4,Bottom,B.Cu,\"Copper,L4,Bot\""));
        Ok(())
    }

    #[test]
    fn kicad_board_lists_inner_copper_in_layer_table() -> Result<(), String> {
        let project = four_layer_sig_gnd_fixture()?;
        let board = kicad_board(&project)?;
        assert!(board.contains("(1 \"In1.Cu\" signal)"));
        assert!(board.contains("(2 \"In2.Cu\" signal)"));
        assert!(board.contains("(31 \"B.Cu\" signal)"));
        Ok(())
    }

    #[test]
    fn pdf_documents_render_both_views_with_valid_cross_references() -> Result<(), String> {
        let mut project = Project::default();
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 101,
            net: 1,
            start: Point::new(5.0, 5.0),
            end: Point::new(40.0, 30.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(20.0, 20.0)),
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 102,
            net: 1,
            position: Point::new(40.0, 30.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 103,
            text: "GND (pour) 100%".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            component: None,
        });
        project.drawn_wires.push(pcbcraft_doc::DrawnWire {
            id: 104,
            net: None,
            points: vec![Point::new(10.0, 5.0), Point::new(20.0, 5.0)],
        });
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            ..Default::default()
        });
        project.labels.push(pcbcraft_doc::Label {
            id: 105,
            kind: "global".into(),
            net: 1,
            position: Point::new(10.0, 5.0),
            rotation: 0.0,
            text: String::new(),
            style: String::new(),
        });
        project.validate()?;
        for view in drawing_views() {
            let pdf = pdf_document(&project, view)?;
            assert!(
                pdf.starts_with(b"%PDF-1.4"),
                "{view}: a PDF names its version"
            );
            assert!(
                pdf.windows(6).any(|w| w == b"%%EOF\n"),
                "{view}: the file ends with EOF"
            );
            let text = String::from_utf8(pdf.clone()).map_err(|_| "PDFs are ASCII")?;
            let xref_at = text.find("\nxref\n").map(|at| at + 1).unwrap_or(usize::MAX);
            let stated: usize = text
                .rsplit_once("startxref\n")
                .map(|(_, tail)| tail.lines().next().unwrap_or_default())
                .and_then(|line| line.trim().parse().ok())
                .unwrap_or(usize::MAX);
            assert_eq!(
                stated, xref_at,
                "the trailer points exactly at the cross-reference table"
            );
            assert_eq!(
                &text[xref_at..xref_at + 4],
                "xref",
                "the cross-reference table sits where the trailer says"
            );
            let entries: Vec<usize> = text[xref_at..]
                .lines()
                .skip(2)
                .take(6)
                .filter_map(|l| l.split(' ').next().and_then(|v| v.parse().ok()))
                .collect();
            assert_eq!(
                entries.len(),
                6,
                "the free slot and the five objects are listed"
            );
            assert_eq!(entries[0], 0, "the first slot is the free entry");
            for (index, offset) in entries[1..].iter().enumerate() {
                assert!(
                    text[*offset..].starts_with(&format!("{} 0 obj", index + 1)),
                    "cross-reference entry {} points at object {}",
                    index + 1,
                    index + 1
                );
            }
            assert!(text.contains("BT /F1"));
            if view == "pcb" {
                assert!(
                    text.contains("(GND \\(pour\\) 100%)"),
                    "board text lands on the page with brackets escaped"
                );
            } else if view == "schematic" {
                assert!(
                    text.contains("({GND})"),
                    "the schematic page draws the global label"
                );
            }
        }
        for view in ["assembly-top", "assembly-bottom"] {
            let ps = postscript(&project, view)?;
            assert!(ps.starts_with("%!PS-Adobe-3.0"), "{view} PostScript opens");
            let hpgl = hpgl_plot(&project, view)?;
            assert!(hpgl.starts_with("IN;SP1;"), "{view} HP-GL opens");
        }
        let fab_ps = postscript(&project, "fab")?;
        assert!(fab_ps.starts_with("%!PS-Adobe-3.0"), "fab PostScript opens");
        let fab_hpgl = hpgl_plot(&project, "fab")?;
        assert!(fab_hpgl.starts_with("IN;SP1;"), "fab HP-GL opens");
        assert!(pdf_document(&project, "layout").is_err());
        assert!(pdf_document(&Project::default(), "pcb")?.starts_with(b"%PDF-1.4"));
        Ok(())
    }

    #[test]
    fn vrml_board_extrudes_outline_and_pads_as_indexed_solids() -> Result<(), String> {
        let project = real_library_project()?;
        let scene = vrml_board(&project)?;
        assert!(
            scene.starts_with("#VRML V2.0 utf8\n"),
            "the scene declares VRML 2.0"
        );
        assert!(
            scene.matches("Shape {").count() == scene.matches("IndexedFaceSet").count(),
            "every shape carries exactly one solid"
        );
        assert!(
            scene.matches("IndexedFaceSet").count() >= 3,
            "the outline and both pads each become a solid"
        );
        for chunk in scene.split("Shape {").skip(1) {
            let points = chunk
                .split_once("point [")
                .ok_or("a solid is missing its points")?
                .1
                .split_once("]")
                .ok_or("points unterminated")?
                .0;
            let count = points
                .split(',')
                .map(str::trim)
                .filter(|p| !p.is_empty() && p.split_whitespace().count() == 3)
                .count();
            let indices = chunk
                .split_once("coordIndex [")
                .ok_or("a solid is missing its indices")?
                .1
                .split_once(']')
                .ok_or("indices unterminated")?
                .0;
            let highest = indices
                .split_whitespace()
                .filter(|t| *t != "-1")
                .map(|t| t.parse::<usize>().unwrap_or(usize::MAX))
                .max()
                .ok_or("a solid has no indices")?;
            assert!(
                highest < count,
                "every index names a point inside the solid"
            );
            assert!(
                indices.matches("-1").count() >= count / 4 + 2,
                "every quad and both caps are terminated"
            );
        }
        assert!(
            scene.contains("diffuseColor 0.13 0.55 0.13"),
            "copper solids are tinted"
        );
        Ok(())
    }

    #[test]
    fn step_board_extrudes_outline_and_pads_with_intact_references() -> Result<(), String> {
        let project = real_library_project()?;
        let step = step_board(&project)?;
        assert!(step.starts_with("ISO-10303-21;\nHEADER;"));
        assert!(step.ends_with("ENDSEC;\nEND-ISO-10303-21;\n"));
        assert!(step.contains("AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }"));
        let data = step
            .split_once("DATA;\n")
            .ok_or("data section missing")?
            .1
            .split_once("ENDSEC;")
            .ok_or("data section unterminated")?
            .0;
        let mut defined = std::collections::BTreeSet::new();
        for line in data.lines() {
            if let Some(rest) = line.strip_prefix('#') {
                let id: u32 = rest
                    .split_whitespace()
                    .next()
                    .and_then(|t| t.split_whitespace().next())
                    .unwrap_or_default()
                    .parse()
                    .map_err(|_| "entity ids must be numbers")?;
                if !defined.insert(id) {
                    return Err("duplicate entity ids".into());
                }
            }
        }
        assert_eq!(defined.iter().next(), Some(&1), "numbering starts at one");
        assert_eq!(
            defined.len(),
            *defined.iter().next_back().unwrap_or(&0) as usize,
            "every id up to the highest is defined"
        );
        let mut references = Vec::new();
        let bytes = data.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b'#' {
                let mut end = index + 1;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                let id: u32 = data[index + 1..end].parse().map_err(|_| "bad reference")?;
                references.push(id);
                index = end;
            } else {
                index += 1;
            }
        }
        assert!(
            references.iter().all(|r| defined.contains(r)),
            "every reference names a defined entity"
        );
        let faces = data.matches("ADVANCED_FACE(").count();
        let outer_bounds = data.matches("FACE_OUTER_BOUND(").count();
        assert_eq!(
            faces, outer_bounds,
            "every face has exactly one outer bound"
        );
        assert!(
            faces >= 18,
            "the outline and both pads close at least six faces each"
        );
        assert_eq!(
            data.matches("MANIFOLD_SOLID_BREP(").count(),
            4,
            "board solid, part box, and one solid per pad"
        );
        assert_eq!(
            data.matches("CLOSED_SHELL(").count(),
            4,
            "every manifold solid has its own closed shell"
        );
        assert!(data.contains("MANIFOLD_SOLID_BREP('PAD_R1_1',"));
        assert!(data.contains("MANIFOLD_SOLID_BREP('PAD_R1_2',"));
        assert!(!data.contains("EDGE_LINE("), "curves use EDGE_CURVE");
        assert_step_shell_edges_balanced(&step)?;
        assert_step_uncertainty_reference(&step)?;
        assert!(data.contains("CARTESIAN_POINT('',(0.0000,0.0000,0.0000))"));
        let ring = vec![Point::new(0.0, 0.0); 100];
        assert!(
            thin_ring(&ring).len() <= 32,
            "long rounded rings are thinned for one file"
        );
        Ok(())
    }

    /// Two parts of the same footprint: R1 with no model on the top side and
    /// R2 with a model reference. R2 is placed at (30, 15), optionally on the
    /// bottom side and rotated.
    fn two_part_project(bottom: bool, rotation: f64) -> Result<Project, String> {
        let mut project = real_library_project()?;
        let mut component = project.components[0].clone();
        component.id = 3;
        component.reference = "R2".into();
        if let Some(lib) = component.library_footprint.as_mut() {
            lib.definition.model = Some(pcbcraft_library::Model3D {
                path: "R_0805.step".into(),
                offset: [0.0; 3],
                scale: [1.0; 3],
                rotate: [0.0; 3],
                cad_part: None,
                body_id: None,
                raw_source: String::new(),
                embedded: Default::default(),
            });
        }
        let mut footprint = project.board.footprints[0].clone();
        footprint.id = 4;
        footprint.component = 3;
        footprint.position = Point::new(30.0, 15.0);
        footprint.rotation = rotation;
        if bottom {
            for pad in &mut footprint.pads {
                if let Some(g) = pad.geometry.as_mut() {
                    g.layers = vec!["B.Cu".into(), "B.Mask".into()];
                }
            }
            if let Some(lib) = component.library_footprint.as_mut() {
                for pad in &mut lib.definition.pads {
                    pad.layers = vec!["B.Cu".into(), "B.Mask".into()];
                }
            }
        }
        project.components.push(component);
        project.board.footprints.push(footprint);
        if !bottom {
            // Placement does not yet accept bottom-side surface-mount parts,
            // so the bottom case is checked on the body list directly.
            project.validate()?;
        }
        Ok(project)
    }
    fn bounds(ring: &[Point]) -> (Point, Point) {
        let mut lo = ring[0];
        let mut hi = ring[0];
        for p in ring {
            lo = Point::new(lo.x.min(p.x), lo.y.min(p.y));
            hi = Point::new(hi.x.max(p.x), hi.y.max(p.y));
        }
        (lo, hi)
    }

    /// Count board and part manifold solids, not per-pad prisms.
    fn step_board_and_part_solid_count(step: &str) -> usize {
        let Ok(data) = step_data_section(step) else {
            return 0;
        };
        step_entity_map(data)
            .values()
            .filter(|body| {
                let Some(rest) = body.strip_prefix("MANIFOLD_SOLID_BREP('") else {
                    return false;
                };
                let Some((name, _)) = rest.split_once('\'') else {
                    return false;
                };
                name == "BOARD" || !name.starts_with("PAD_")
            })
            .count()
    }

    fn fixture_bytes(name: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap_or_default()
    }

    fn assert_step_uncertainty_reference(step: &str) -> Result<(), String> {
        let data = step_data_section(step)?;
        let marker = "GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#";
        let start = data.find(marker).ok_or("uncertainty context is missing")? + marker.len();
        let end = data[start..]
            .find(')')
            .ok_or("uncertainty reference is malformed")?
            + start;
        let id: u32 = data[start..end]
            .parse()
            .map_err(|_| "uncertainty reference is malformed")?;
        let map = step_entity_map(data);
        let body = map.get(&id).ok_or("uncertainty entity is missing")?;
        assert!(
            body.starts_with("UNCERTAINTY_MEASURE_WITH_UNIT("),
            "the uncertainty context must point at a measure entity, not {body}"
        );
        Ok(())
    }

    fn assert_step_shell_edges_balanced(step: &str) -> Result<(), String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let mut balance = BTreeMap::<u32, i32>::new();
        for body in map.values() {
            if !body.starts_with("ORIENTED_EDGE(") {
                continue;
            }
            let refs = step_entity_refs(body);
            let Some(&edge) = refs.last() else {
                return Err("oriented edge record is missing its curve".into());
            };
            let forward = body.contains(".T.)");
            let backward = body.contains(".F.)");
            if forward == backward {
                return Err("oriented edge record has an ambiguous sense".into());
            }
            *balance.entry(edge).or_insert(0) += if forward { 1 } else { -1 };
        }
        for (edge, net) in &balance {
            if *net != 0 {
                return Err(format!(
                    "edge #{edge} is not shared by two faces with opposite orientation"
                ));
            }
        }
        let curves = map
            .values()
            .filter(|body| body.starts_with("EDGE_CURVE("))
            .count();
        if balance.len() != curves {
            return Err("some edge curves are not referenced twice in the shell".into());
        }
        Ok(())
    }

    fn step_data_section(step: &str) -> Result<&str, String> {
        let after_data = step
            .split_once("DATA;\n")
            .ok_or_else(|| "data section missing".to_string())?
            .1;
        after_data
            .split_once("ENDSEC;")
            .ok_or_else(|| "data section unterminated".to_string())
            .map(|(body, _)| body)
    }

    fn step_entity_map(data: &str) -> BTreeMap<u32, String> {
        let mut map = BTreeMap::new();
        for line in data.lines() {
            let Some(rest) = line.strip_prefix('#') else {
                continue;
            };
            let (id_text, body) = match rest.split_once(' ') {
                Some(pair) => pair,
                None => continue,
            };
            let Ok(id) = id_text.parse::<u32>() else {
                continue;
            };
            let body = body.strip_prefix('=').unwrap_or(body).trim();
            let body = body.strip_suffix(';').unwrap_or(body);
            map.insert(id, body.to_string());
        }
        map
    }

    /// Every `#id` in `body` where `id` ends at a comma or closing parenthesis.
    fn step_entity_refs(body: &str) -> Vec<u32> {
        let mut refs = Vec::new();
        let bytes = body.as_bytes();
        let mut index = 0usize;
        while index < bytes.len() {
            if bytes[index] == b'#' {
                let start = index + 1;
                let mut end = start;
                while end < bytes.len() && bytes[end].is_ascii_digit() {
                    end += 1;
                }
                if end > start
                    && let Ok(id) = body[start..end].parse::<u32>()
                {
                    let next = bytes.get(end).copied();
                    if matches!(next, Some(b',') | Some(b')')) {
                        refs.push(id);
                    }
                }
                index = end;
            } else {
                index += 1;
            }
        }
        refs
    }

    fn step_coords_triple(body: &str) -> Result<[f64; 3], String> {
        for segment in body.rsplit('(') {
            let Some(close) = segment.find(')') else {
                continue;
            };
            let triple = segment[..close].trim();
            let parts: Vec<&str> = triple.split(',').map(str::trim).collect();
            if parts.len() != 3 {
                continue;
            }
            let mut values = [0.0; 3];
            let mut ok = true;
            for (slot, text) in values.iter_mut().zip(parts) {
                match text.parse::<f64>() {
                    Ok(v) => *slot = v,
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                return Ok(values);
            }
        }
        Err("coordinates missing".into())
    }

    type StepAxis2Placement = ([f64; 3], [f64; 3], [f64; 3]);

    fn step_axis_triple(map: &BTreeMap<u32, String>, id: u32) -> Result<[f64; 3], String> {
        let body = map.get(&id).ok_or("axis entity missing")?;
        if body.starts_with("VERTEX_POINT(") {
            let point = step_entity_refs(body)
                .into_iter()
                .next()
                .ok_or("vertex point reference missing")?;
            return step_axis_triple(map, point);
        }
        step_coords_triple(body)
    }

    fn step_ref_after(body: &str) -> Result<u32, String> {
        let start = body.find('#').ok_or("reference missing")? + 1;
        let digits: String = body[start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits
            .parse()
            .map_err(|_| "bad reference after hash".to_string())
    }

    fn step_axis2_placement(
        map: &BTreeMap<u32, String>,
        id: u32,
    ) -> Result<StepAxis2Placement, String> {
        let body = map.get(&id).ok_or("placement entity missing")?;
        let point = step_ref_after(body)?;
        let after_point = body
            .split_once(&format!("#{point}"))
            .ok_or("placement point missing")?
            .1;
        let z_axis = step_ref_after(after_point)?;
        let after_z = after_point
            .split_once(&format!("#{z_axis}"))
            .ok_or("placement axis missing")?
            .1;
        let x_axis = step_ref_after(after_z)?;
        Ok((
            step_axis_triple(map, point)?,
            step_axis_triple(map, z_axis)?,
            step_axis_triple(map, x_axis)?,
        ))
    }

    fn step_occurrence_local_placement(
        step: &str,
        part: &str,
    ) -> Result<StepAxis2Placement, String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let marker = format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('{part}'");
        let (occurrence_id, occurrence_body) = map
            .iter()
            .find(|(_, body)| body.starts_with(&marker))
            .map(|(id, body)| (*id, body.as_str()))
            .ok_or("occurrence missing")?;
        let pd_refs: Vec<u32> = step_entity_refs(occurrence_body);
        if pd_refs.len() != 2 {
            return Err("occurrence must relate two product definitions".into());
        }
        let occurrence_shape_id = map
            .iter()
            .find(|(_, body)| {
                body.starts_with("PRODUCT_DEFINITION_SHAPE(")
                    && step_entity_refs(body) == vec![occurrence_id]
            })
            .map(|(id, _)| *id)
            .ok_or("occurrence product definition shape missing")?;
        let context_body = map
            .values()
            .find(|body| {
                body.starts_with("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(")
                    && step_entity_refs(body)
                        .last()
                        .is_some_and(|pds| *pds == occurrence_shape_id)
            })
            .ok_or("context dependent shape representation missing")?;
        let relation = step_entity_refs(context_body)
            .first()
            .copied()
            .ok_or("representation relation missing")?;
        let relation_body = map.get(&relation).ok_or("relation entity missing")?;
        let marker = "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#";
        let transform_pos = relation_body
            .find(marker)
            .ok_or("transform in relation missing")?
            + marker.len();
        let transform_digits: String = relation_body[transform_pos..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let transform: u32 = transform_digits
            .parse()
            .map_err(|_| "bad transform reference")?;
        let transform_body = map.get(&transform).ok_or("transform entity missing")?;
        if !transform_body.starts_with("ITEM_DEFINED_TRANSFORMATION(") {
            return Err("transform entity is not an item defined transformation".into());
        }
        let refs = step_entity_refs(transform_body);
        if refs.len() != 2 {
            return Err("item defined transformation must name two placements".into());
        }
        step_axis2_placement(&map, refs[0])
    }

    fn step_occurrence_representation_placements(
        step: &str,
        part: &str,
    ) -> Result<(Vec<u32>, Vec<u32>, u32, u32), String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let marker = format!("NEXT_ASSEMBLY_USAGE_OCCURRENCE('{part}'");
        let (occurrence_id, _) = map
            .iter()
            .find(|(_, body)| body.starts_with(&marker))
            .map(|(id, body)| (*id, body.as_str()))
            .ok_or("occurrence missing")?;
        let occurrence_shape_id = map
            .iter()
            .find(|(_, body)| {
                body.starts_with("PRODUCT_DEFINITION_SHAPE(")
                    && step_entity_refs(body) == vec![occurrence_id]
            })
            .map(|(id, _)| *id)
            .ok_or("occurrence product definition shape missing")?;
        let context_body = map
            .values()
            .find(|body| {
                body.starts_with("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(")
                    && step_entity_refs(body)
                        .last()
                        .is_some_and(|pds| *pds == occurrence_shape_id)
            })
            .ok_or("context dependent shape representation missing")?;
        let context_refs = step_entity_refs(context_body);
        let relation = *context_refs
            .first()
            .ok_or("representation relation missing")?;
        let relation_body = map.get(&relation).ok_or("relation entity missing")?;
        let (board_rep, vendor_rep) =
            crate::step_merge::representation_relationship_shape_ids(relation_body)?;
        let marker = "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#";
        let transform_pos = relation_body
            .find(marker)
            .ok_or("transform in relation missing")?
            + marker.len();
        let transform_digits: String = relation_body[transform_pos..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let transform: u32 = transform_digits
            .parse()
            .map_err(|_| "bad transform reference")?;
        let transform_body = map.get(&transform).ok_or("transform entity missing")?;
        let placement_refs = step_entity_refs(transform_body);
        if placement_refs.len() != 2 {
            return Err("item defined transformation must name two placements".into());
        }
        let vendor_items = step_shape_representation_items_for_id(&map, vendor_rep)?;
        let board_items = step_shape_representation_items_for_id(&map, board_rep)?;
        Ok((
            vendor_items,
            board_items,
            placement_refs[1],
            placement_refs[0],
        ))
    }

    fn step_shape_representation_items_for_id(
        map: &BTreeMap<u32, String>,
        id: u32,
    ) -> Result<Vec<u32>, String> {
        let body = map.get(&id).ok_or("shape representation missing")?;
        crate::step_merge::shape_representation_item_ids(body)
    }

    fn step_advanced_face_normal(
        map: &BTreeMap<u32, String>,
        face_id: u32,
    ) -> Result<[f64; 3], String> {
        let face = map.get(&face_id).ok_or("face missing")?;
        // The plane follows every bound of the face, and a face with holes has more than one.
        let plane = step_entity_refs(face)
            .last()
            .copied()
            .ok_or("face plane missing")?;
        let plane_body = map.get(&plane).ok_or("plane missing")?;
        let placement = step_entity_refs(plane_body)
            .first()
            .copied()
            .ok_or("plane placement missing")?;
        let (_, z_axis, _) = step_axis2_placement(map, placement)?;
        Ok(z_axis)
    }

    fn assert_step_board_side_normals_point_outward(step: &str) -> Result<(), String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let board_body = map
            .values()
            .find(|body| body.starts_with("MANIFOLD_SOLID_BREP('BOARD',"))
            .ok_or("board solid missing")?;
        let shell = step_entity_refs(board_body)
            .first()
            .copied()
            .ok_or("board shell missing")?;
        let shell_body = map.get(&shell).ok_or("board shell missing")?;
        let face_ids = step_entity_refs(shell_body);
        let mut centroid = [0.0f64; 2];
        let mut count = 0usize;
        for body in map.values() {
            if !body.starts_with("CARTESIAN_POINT('',(") {
                continue;
            }
            let coords = step_coords_triple(body)?;
            if coords[2].abs() < 1e-6 {
                centroid[0] += coords[0];
                centroid[1] += coords[1];
                count += 1;
            }
        }
        if count == 0 {
            return Err("board footprint has no bottom points".into());
        }
        centroid[0] /= count as f64;
        centroid[1] /= count as f64;
        for face_id in face_ids {
            let normal = step_advanced_face_normal(&map, face_id)?;
            if normal[2].abs() > 0.5 {
                continue;
            }
            let plane = step_entity_refs(map.get(&face_id).ok_or("face missing")?)
                .get(1)
                .copied()
                .ok_or("face plane missing")?;
            let plane_body = map.get(&plane).ok_or("plane missing")?;
            let placement = step_entity_refs(plane_body)
                .first()
                .copied()
                .ok_or("plane placement missing")?;
            let (origin, _, _) = step_axis2_placement(&map, placement)?;
            let outward = [origin[0] - centroid[0], origin[1] - centroid[1]];
            let dot = normal[0] * outward[0] + normal[1] * outward[1];
            if dot <= 0.0 {
                return Err("a board side face normal points inward".into());
            }
        }
        Ok(())
    }

    fn assert_step_board_cap_normals_point_outward(step: &str) -> Result<(), String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let board_body = map
            .values()
            .find(|body| body.starts_with("MANIFOLD_SOLID_BREP('BOARD',"))
            .ok_or("board solid missing")?;
        let shell = step_entity_refs(board_body)
            .first()
            .copied()
            .ok_or("board shell missing")?;
        let shell_body = map.get(&shell).ok_or("board shell missing")?;
        let mut saw_bottom = false;
        let mut saw_top = false;
        for face_id in step_entity_refs(shell_body) {
            let normal = step_advanced_face_normal(&map, face_id)?;
            if normal[2] < -0.9 {
                saw_bottom = true;
            } else if normal[2] > 0.9 {
                saw_top = true;
            }
        }
        if !saw_bottom {
            return Err("the board bottom cap normal does not point down".into());
        }
        if !saw_top {
            return Err("the board top cap normal does not point up".into());
        }
        Ok(())
    }

    fn normalize3(v: [f64; 3]) -> [f64; 3] {
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len < 1e-12 {
            [1.0, 0.0, 0.0]
        } else {
            [v[0] / len, v[1] / len, v[2] / len]
        }
    }

    fn assert_close3(label: &str, got: [f64; 3], want: [f64; 3]) -> Result<(), String> {
        for (value, target) in got.iter().zip(want.iter()) {
            if (value - target).abs() > 1e-3 {
                return Err(format!("{label}: got {:?} want {:?}", got, want));
            }
        }
        Ok(())
    }

    #[test]
    fn step_board_without_models_is_byte_identical_to_before() -> Result<(), String> {
        let project = real_library_project()?;
        let plain = step_board(&project)?;
        let with_loader = step_board_with_models(&project, &|_| None)?.text;
        assert_eq!(plain, with_loader);
        Ok(())
    }

    #[test]
    fn step_board_falls_back_to_the_box_when_the_model_is_missing() -> Result<(), String> {
        let project = two_part_project(false, 0.0)?;
        let export = step_board_with_models(&project, &|_| None)?;
        assert_eq!(
            export.text.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, one solid per pad, and both parts stay boxes when no file loads"
        );
        assert!(
            export.notes.iter().any(|n| n.starts_with("R2:")),
            "the missing model is reported: {:?}",
            export.notes
        );
        Ok(())
    }

    #[test]
    fn step_board_places_a_model_with_the_footprint_matrix() -> Result<(), String> {
        let mut project = two_part_project(false, 90.0)?;
        if let Some(lib) = project
            .components
            .iter_mut()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.library_footprint.as_mut())
            && let Some(model) = lib.definition.model.as_mut()
        {
            model.path = "offset_box.step".into();
            model.offset = [1.0, 2.0, 0.5];
        }
        let footprint = project
            .board
            .footprints
            .iter()
            .find(|fp| {
                project
                    .components
                    .iter()
                    .any(|c| c.id == fp.component && c.reference == "R2")
            })
            .ok_or("R2 footprint missing")?
            .clone();
        let model = project
            .components
            .iter()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.library_footprint.as_ref())
            .and_then(|l| l.definition.model.as_ref())
            .ok_or("R2 model missing")?
            .clone();
        let bytes = fixture_bytes("offset_box.step");
        let export = step_board_with_models(&project, &|path| {
            if path.ends_with("offset_box.step") {
                Some(bytes.clone())
            } else {
                None
            }
        })?;
        assert!(
            export.text.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE('R2'"),
            "R2 is placed as an assembly occurrence"
        );
        assert!(
            export.text.contains("PRODUCT('R2'"),
            "the vendor body keeps a product entry for R2"
        );
        assert_eq!(
            export.text.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, four pad solids, the R1 box, and the vendor solid embedded for R2"
        );
        let matrix = model_matrix(
            &model,
            footprint.position,
            footprint.rotation,
            false,
            project.board.thickness,
        );
        let (origin, z_axis, x_axis) = step_occurrence_local_placement(&export.text, "R2")?;
        let want_origin = apply_matrix(&matrix, [0.0, 0.0, 0.0]);
        let mut zero_offset = model.clone();
        zero_offset.offset = [0.0; 3];
        let matrix_without_offset = model_matrix(
            &zero_offset,
            footprint.position,
            footprint.rotation,
            false,
            project.board.thickness,
        );
        let origin_without_offset = apply_matrix(&matrix_without_offset, [0.0, 0.0, 0.0]);
        let shift = [
            origin[0] - origin_without_offset[0],
            origin[1] - origin_without_offset[1],
            origin[2] - origin_without_offset[2],
        ];
        let shift_len = (shift[0] * shift[0] + shift[1] * shift[1] + shift[2] * shift[2]).sqrt();
        if shift_len < 1e-3 {
            return Err("the model offset must move the occurrence origin".into());
        }
        assert_close3("occurrence origin", origin, want_origin)?;
        let want_z = normalize3([
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[0] - want_origin[0],
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[1] - want_origin[1],
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[2] - want_origin[2],
        ]);
        let want_x = normalize3([
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[0] - want_origin[0],
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[1] - want_origin[1],
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[2] - want_origin[2],
        ]);
        assert_close3("occurrence z axis", z_axis, want_z)?;
        assert_close3("occurrence x axis", x_axis, want_x)?;
        let (vendor_items, board_items, vendor_origin, board_placement) =
            step_occurrence_representation_placements(&export.text, "R2")?;
        if !vendor_items.contains(&vendor_origin) {
            return Err("vendor shape representation must list the identity placement".into());
        }
        if !board_items.contains(&board_placement) {
            return Err("board shape representation must list the footprint placement".into());
        }
        let export_map = step_entity_map(step_data_section(&export.text)?);
        let (origin, z_axis, x_axis) = step_axis2_placement(&export_map, board_placement)?;
        let want_origin = apply_matrix(&matrix, [0.0, 0.0, 0.0]);
        assert_close3("board placement origin", origin, want_origin)?;
        let want_z = normalize3([
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[0] - want_origin[0],
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[1] - want_origin[1],
            apply_matrix(&matrix, [0.0, 0.0, 1.0])[2] - want_origin[2],
        ]);
        let want_x = normalize3([
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[0] - want_origin[0],
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[1] - want_origin[1],
            apply_matrix(&matrix, [1.0, 0.0, 0.0])[2] - want_origin[2],
        ]);
        assert_close3("board placement z axis", z_axis, want_z)?;
        assert_close3("board placement x axis", x_axis, want_x)?;
        let (vendor_origin_pt, vendor_z, vendor_x) =
            step_axis2_placement(&export_map, vendor_origin)?;
        assert_close3("vendor identity origin", vendor_origin_pt, [0.0, 0.0, 0.0])?;
        assert_close3("vendor identity z axis", vendor_z, [0.0, 0.0, 1.0])?;
        assert_close3("vendor identity x axis", vendor_x, [1.0, 0.0, 0.0])?;
        Ok(())
    }

    #[test]
    fn step_board_places_an_advanced_brep_vendor_model() -> Result<(), String> {
        let mut project = two_part_project(false, 0.0)?;
        if let Some(lib) = project
            .components
            .iter_mut()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.library_footprint.as_mut())
            && let Some(model) = lib.definition.model.as_mut()
        {
            model.path = "absr_vendor.step".into();
        }
        let bytes = fixture_bytes("absr_vendor.step");
        let export = step_board_with_models(&project, &|path| {
            if path.ends_with("absr_vendor.step") {
                Some(bytes.clone())
            } else {
                None
            }
        })?;
        assert!(
            export.text.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE('R2'"),
            "R2 is placed as an assembly occurrence"
        );
        assert!(
            export.text.contains("ADVANCED_BREP_SHAPE_REPRESENTATION("),
            "the vendor advanced brep representation stays in the export"
        );
        assert_eq!(
            export.text.matches("MANIFOLD_SOLID_BREP('box',").count(),
            1,
            "the vendor brep solid must be embedded from the fixture"
        );
        assert!(
            !export.notes.iter().any(|n| n.starts_with("R2:")),
            "a loaded advanced brep vendor model must not fall back to a box: {:?}",
            export.notes
        );
        Ok(())
    }

    #[test]
    fn step_board_exports_a_dense_outline_within_the_entity_limit() -> Result<(), String> {
        let mut project = real_library_project()?;
        let n = 4096usize;
        let mut outline = Vec::with_capacity(n);
        for i in 0..n {
            let t = 2.0 * std::f64::consts::PI * (i as f64) / (n as f64);
            outline.push(Point::new(50.0 + 40.0 * t.cos(), 50.0 + 40.0 * t.sin()));
        }
        project.board.width = 100.0;
        project.board.height = 100.0;
        project.board.outline = Some(outline);
        let step = step_board(&project)?;
        let entities = step_data_section(&step)?
            .lines()
            .filter(|line| line.starts_with('#'))
            .count();
        assert!(
            entities as u32 <= STEP_MAX_ENTITIES,
            "dense outline export used {entities} entities"
        );
        assert!(
            step.contains("MANIFOLD_SOLID_BREP('BOARD',"),
            "the thinned outline still closes a board solid"
        );
        Ok(())
    }

    #[test]
    fn step_board_places_a_faceted_brep_vendor_model() -> Result<(), String> {
        let mut project = two_part_project(false, 0.0)?;
        if let Some(lib) = project
            .components
            .iter_mut()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.library_footprint.as_mut())
            && let Some(model) = lib.definition.model.as_mut()
        {
            model.path = "faceted_vendor.step".into();
        }
        let bytes = fixture_bytes("faceted_vendor.step");
        let export = step_board_with_models(&project, &|path| {
            if path.ends_with("faceted_vendor.step") {
                Some(bytes.clone())
            } else {
                None
            }
        })?;
        assert!(
            export.text.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE('R2'"),
            "R2 is placed as an assembly occurrence"
        );
        assert!(
            export.text.contains("FACETED_BREP_SHAPE_REPRESENTATION("),
            "the vendor faceted brep representation stays in the export"
        );
        assert_eq!(
            export.text.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, four pad solids, the R1 box, and the vendor solid for R2"
        );
        assert!(
            !export.notes.iter().any(|n| n.starts_with("R2:")),
            "a loaded faceted vendor model must not fall back to a box: {:?}",
            export.notes
        );
        Ok(())
    }

    #[test]
    fn step_board_keeps_a_vendor_record_wrapped_over_several_lines() -> Result<(), String> {
        let mut project = two_part_project(false, 0.0)?;
        if let Some(lib) = project
            .components
            .iter_mut()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.library_footprint.as_mut())
            && let Some(model) = lib.definition.model.as_mut()
        {
            model.path = "wrapped_vendor.step".into();
        }
        let bytes = fixture_bytes("wrapped_vendor.step");
        let export = step_board_with_models(&project, &|path| {
            if path.ends_with("wrapped_vendor.step") {
                Some(bytes.clone())
            } else {
                None
            }
        })?;
        assert!(
            export
                .text
                .contains("MANIFOLD_SOLID_BREP('wrapped_vendor_marker',#"),
            "the board export must include the full wrapped vendor solid record"
        );
        assert_eq!(
            export.text.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, four pad solids, the R1 box, and the vendor solid for R2"
        );
        assert!(
            !export.notes.iter().any(|n| n.starts_with("R2:")),
            "a wrapped vendor model must not fall back to a box: {:?}",
            export.notes
        );
        Ok(())
    }

    #[test]
    fn step_board_places_a_box_for_a_part_without_a_model() -> Result<(), String> {
        let project = two_part_project(false, 0.0)?;
        let step = step_board(&project)?;
        assert_eq!(
            step_board_and_part_solid_count(&step),
            3,
            "one board solid and one box solid per placed part"
        );
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, one solid per pad, and one solid for each placed part"
        );
        assert!(step.contains("MANIFOLD_SOLID_BREP('BOARD',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('PAD_R1_1',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('PAD_R1_2',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('PAD_R2_1',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('PAD_R2_2',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('R1',"));
        assert!(step.contains("MANIFOLD_SOLID_BREP('R2',"));
        let boxes = part_bodies::part_boxes(&project);
        assert_eq!(boxes.len(), 2);
        let first = &boxes[0];
        let (lo, hi) = bounds(&first.ring);
        // The 0805 courtyard is 3.36 by 1.9 millimetres around the part origin.
        assert!(((hi.x - lo.x) - 3.36).abs() < 0.01, "{lo:?} {hi:?}");
        assert!(((hi.y - lo.y) - 1.9).abs() < 0.01, "{lo:?} {hi:?}");
        assert!(((lo.x + hi.x) / 2.0 - 10.0).abs() < 0.01);
        let thickness = project.board.thickness;
        assert!((first.z0 - thickness).abs() < 1e-9);
        assert!((first.z1 - thickness - part_bodies::DEFAULT_BODY_HEIGHT_MM).abs() < 1e-9);
        // The part with a model gets the same box shape for now.
        let (mlo, mhi) = bounds(&boxes[1].ring);
        assert!(((mhi.x - mlo.x) - 3.36).abs() < 0.01);
        assert!(((mlo.x + mhi.x) / 2.0 - 30.0).abs() < 0.01);
        Ok(())
    }

    #[test]
    fn step_board_places_bottom_side_parts_below_the_board() -> Result<(), String> {
        let mut project = two_part_project(true, 90.0)?;
        // An off-centre courtyard makes the x mirror visible.
        if let Some(lib) = project.components[1].library_footprint.as_mut() {
            lib.definition.graphics = vec![pcbcraft_library::Graphic::Rectangle {
                start: Point::new(-1.0, -1.0),
                end: Point::new(3.0, 1.0),
                width: 0.05,
                fill: "none".into(),
                layer: "F.CrtYd".into(),
            }];
        }
        let boxes = part_bodies::part_boxes(&project);
        assert_eq!(boxes.len(), 2);
        let bottom = &boxes[1];
        assert!(
            (bottom.z1 - 0.0).abs() < 1e-9,
            "top of the box is the bottom face"
        );
        assert!(bottom.z0 < -1.0, "the box hangs below the board");
        // Mirrored in x the courtyard spans x -3..1; the part turns counter
        // clockwise, so local x maps to board y as x: 12..16 around the origin
        // (30, 15). Without the mirror it would be 14..18.
        let (lo, hi) = bounds(&bottom.ring);
        assert!(((hi.x - lo.x) - 2.0).abs() < 0.01, "{lo:?} {hi:?}");
        assert!(((hi.y - lo.y) - 4.0).abs() < 0.01, "{lo:?} {hi:?}");
        assert!(((lo.x + hi.x) / 2.0 - 30.0).abs() < 0.01);
        assert!(((lo.y + hi.y) / 2.0 - 14.0).abs() < 0.01, "{lo:?} {hi:?}");
        let mut area = 0.0;
        for i in 0..bottom.ring.len() {
            let a = bottom.ring[i];
            let b = bottom.ring[(i + 1) % bottom.ring.len()];
            area += a.x * b.y - b.x * a.y;
        }
        assert!(area > 0.0, "the ring stays counter-clockwise");
        Ok(())
    }

    #[test]
    fn vrml_board_lists_the_same_bodies_as_step() -> Result<(), String> {
        let project = two_part_project(false, 0.0)?;
        let plain = {
            let mut p = project.clone();
            p.board.footprints.clear();
            p
        };
        let with = vrml_board(&project)?;
        let without = vrml_board(&plain)?;
        assert_eq!(
            with.matches("IndexedFaceSet").count(),
            without.matches("IndexedFaceSet").count() + 2 + 4,
            "two bodies and the four pads of the parts"
        );
        let top = project.board.thickness + part_bodies::DEFAULT_BODY_HEIGHT_MM;
        assert!(with.contains(&f64s(top)), "body tops are written");
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP(").count(),
            7,
            "board solid, pad solids, and one part box per reference"
        );
        Ok(())
    }

    #[test]
    fn step_board_with_no_parts_writes_only_the_board_solid() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        let step = step_board(&project)?;
        assert_eq!(step.matches("MANIFOLD_SOLID_BREP(").count(), 1);
        assert_eq!(step.matches("CLOSED_SHELL(").count(), 1);
        assert!(step.contains("MANIFOLD_SOLID_BREP('BOARD',"));
        assert_eq!(
            step.matches("ADVANCED_FACE(").count(),
            6,
            "only the board slab"
        );
        assert!(!step.contains("EDGE_LINE("), "curves use EDGE_CURVE");
        assert_step_shell_edges_balanced(&step)?;
        Ok(())
    }

    #[test]
    fn step_board_keeps_every_outline_vertex_past_thirty_two() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 100.0;
        project.board.height = 100.0;
        let count = 40usize;
        let outline: Vec<Point> = (0..count)
            .map(|index| {
                let t = index as f64 / count as f64 * std::f64::consts::TAU;
                Point::new(50.0 + 40.0 * t.cos(), 50.0 + 40.0 * t.sin())
            })
            .collect();
        project.board.outline = Some(outline);
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("EDGE_CURVE(").count(),
            3 * count,
            "the board prism shares three edges per outline vertex"
        );
        assert_step_shell_edges_balanced(&step)?;
        Ok(())
    }

    #[test]
    fn step_board_clockwise_outline_closes_a_manifold_solid() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(0.0, 30.0),
            Point::new(40.0, 30.0),
            Point::new(40.0, 0.0),
        ]);
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP(").count(),
            1,
            "only the board solid is written"
        );
        assert_step_shell_edges_balanced(&step)?;
        assert_step_board_side_normals_point_outward(&step)?;
        assert_step_board_cap_normals_point_outward(&step)?;
        Ok(())
    }

    #[test]
    fn step_board_drops_repeated_outline_vertices() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP(").count(),
            1,
            "repeated vertices still make one board solid"
        );
        assert_step_shell_edges_balanced(&step)?;
        Ok(())
    }

    #[test]
    fn step_board_cuts_an_inner_circular_cutout_from_the_solid() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project
            .board
            .cutouts
            .push(pcbcraft_doc::Cutout::circle(1, Point::new(11.0, 13.0), 4.0));
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP(").count(),
            1,
            "one board solid holds the whole shell"
        );
        assert!(
            step.matches("FACE_INNER_BOUND(").count() >= 2,
            "the cutout must open the top and bottom caps"
        );
        assert!(
            !step_board_top_cap_covers_point(&step, 11.1, 13.2)?,
            "material must not cover the cutout centre on the top cap"
        );
        assert_step_shell_edges_balanced(&step)?;
        Ok(())
    }

    #[test]
    fn step_board_notches_the_solid_where_a_cutout_crosses_the_edge() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        // The upper right quarter of the board is missing.
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 20.0),
            Point::new(20.0, 20.0),
            Point::new(20.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        project
            .board
            .cutouts
            .push(pcbcraft_doc::Cutout::circle(1, Point::new(20.0, 25.0), 3.0));
        let step = step_board(&project)?;
        assert_eq!(step.matches("MANIFOLD_SOLID_BREP('BOARD',").count(), 1);
        assert_eq!(
            step.matches("FACE_INNER_BOUND(").count(),
            0,
            "a cutout open to the edge is part of the outline, not a hole"
        );
        assert!(
            !step_board_top_cap_covers_point(&step, 18.1, 25.2)?,
            "the notch must be open"
        );
        assert!(
            step_board_top_cap_covers_point(&step, 5.1, 25.2)?,
            "the rest of the board must stay"
        );
        assert_step_shell_edges_balanced(&step)
    }

    #[test]
    fn step_board_writes_one_solid_for_each_piece_a_slot_leaves() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        // Two plates joined by a bridge, and a slot across the whole bridge.
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(15.0, 0.0),
            Point::new(15.0, 10.0),
            Point::new(25.0, 10.0),
            Point::new(25.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 30.0),
            Point::new(25.0, 30.0),
            Point::new(25.0, 20.0),
            Point::new(15.0, 20.0),
            Point::new(15.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        let slot = vec![
            Point::new(19.0, 8.0),
            Point::new(21.0, 8.0),
            Point::new(21.0, 22.0),
            Point::new(19.0, 22.0),
        ];
        project
            .board
            .cutouts
            .push(pcbcraft_doc::Cutout::path(1, slot, Vec::new()));
        let step = step_board(&project)?;
        assert_eq!(
            step.matches("MANIFOLD_SOLID_BREP('BOARD',").count(),
            2,
            "each separate piece of the board is its own solid"
        );
        assert_eq!(step.matches("CLOSED_SHELL(").count(), 2);
        assert_step_shell_edges_balanced(&step)
    }

    fn step_board_top_cap_covers_point(step: &str, x: f64, y: f64) -> Result<bool, String> {
        let data = step_data_section(step)?;
        let map = step_entity_map(data);
        let board_body = map
            .values()
            .find(|body| body.starts_with("MANIFOLD_SOLID_BREP('BOARD',"))
            .ok_or("board solid missing")?;
        let shell = step_entity_refs(board_body)
            .first()
            .copied()
            .ok_or("board shell missing")?;
        let shell_body = map.get(&shell).ok_or("board shell missing")?;
        let at = Point::new(x, y);
        for face_id in step_entity_refs(shell_body) {
            let normal = step_advanced_face_normal(&map, face_id)?;
            if normal[2] <= 0.9 {
                continue;
            }
            let face_body = map.get(&face_id).ok_or("face missing")?;
            if !step_face_covers_point(&map, face_body, at)? {
                continue;
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn step_face_covers_point(
        map: &BTreeMap<u32, String>,
        face_body: &str,
        at: Point,
    ) -> Result<bool, String> {
        let refs = step_entity_refs(face_body);
        let bound = refs.first().copied().ok_or("face bound missing")?;
        let bound_body = map.get(&bound).ok_or("face bound missing")?;
        let outer_loop = if bound_body.starts_with("FACE_OUTER_BOUND(") {
            step_entity_refs(bound_body)
                .first()
                .copied()
                .ok_or("outer loop missing")?
        } else {
            return Err("face bound is not an outer bound".into());
        };
        if !point_in_step_loop(map, outer_loop, at)? {
            return Ok(false);
        }
        for bound_id in refs.iter().skip(1) {
            let Some(bound_body) = map.get(bound_id) else {
                continue;
            };
            if !bound_body.starts_with("FACE_INNER_BOUND(") {
                continue;
            }
            let inner_loop = step_entity_refs(bound_body)
                .first()
                .copied()
                .ok_or("inner loop missing")?;
            if point_in_step_loop(map, inner_loop, at)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    fn point_in_step_loop(
        map: &BTreeMap<u32, String>,
        loop_id: u32,
        at: Point,
    ) -> Result<bool, String> {
        let loop_body = map.get(&loop_id).ok_or("edge loop missing")?;
        let oriented: Vec<u32> = step_entity_refs(loop_body);
        let mut vertices = Vec::new();
        for edge_id in oriented {
            let edge_body = map.get(&edge_id).ok_or("oriented edge missing")?;
            let forward = edge_body.contains(".T.)");
            let backward = edge_body.contains(".F.)");
            if forward == backward {
                return Err("oriented edge record has an ambiguous sense".into());
            }
            let curve = step_entity_refs(edge_body)
                .last()
                .copied()
                .ok_or("oriented edge curve missing")?;
            let curve_body = map.get(&curve).ok_or("edge curve missing")?;
            let curve_ends = step_entity_refs(curve_body);
            let v_start = curve_ends
                .first()
                .copied()
                .ok_or("edge curve start missing")?;
            let v_end = curve_ends.get(1).copied().ok_or("edge curve end missing")?;
            let vertex = if forward { v_start } else { v_end };
            let vertex_body = map.get(&vertex).ok_or("vertex missing")?;
            let point = step_entity_refs(vertex_body)
                .first()
                .copied()
                .ok_or("vertex point missing")?;
            let point_body = map.get(&point).ok_or("point missing")?;
            let coords = step_coords_triple(point_body)?;
            vertices.push(Point::new(coords[0], coords[1]));
        }
        Ok(pcbcraft_geom::point_in_polygon(at, &vertices))
    }

    use std::collections::BTreeMap;
    fn real_library_project() -> Result<Project, String> {
        let definition = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/device.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "R")
        .ok_or("fixture resistor missing")?;
        let footprint = pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/R_0805_2012Metric.kicad_mod"
        ))
        .map_err(|e| e.to_string())?;
        let pins = definition
            .pins
            .iter()
            .filter(|p| p.unit <= 1 && p.body_style <= 1)
            .map(|p| pcbcraft_doc::Pin {
                number: p.number.clone(),
                name: p.name.clone(),
                offset: p.position,
                net: None,
                electrical_type: p.electrical_type.clone(),
                direction: Some(p.angle),
                appearances: Default::default(),
                unit: 1,
            })
            .collect();
        let pads = footprint
            .pads
            .iter()
            .map(|p| pcbcraft_doc::Pad {
                number: p.number.clone(),
                offset: p.position,
                diameter: p.size.x.min(p.size.y),
                net: None,
                geometry: Some(p.clone()),
                castellated: Default::default(),
            })
            .collect();
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            id: 1,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "library".into(),
            position: Point::new(20.0, 20.0),
            rotation: 0.0,
            pins,
            library_symbol: Some(pcbcraft_doc::LibrarySymbol {
                library: "Device".into(),
                unit: 1,
                definition,
            }),
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Resistor_SMD".into(),
                definition: footprint,
            }),
            compliance: Default::default(),
            fields: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sheet: Default::default(),
            sourcing: Default::default(),
            units: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pads,
            locked: Default::default(),
            preserved: Default::default(),
            side: Default::default(),
        });
        project.validate()?;
        Ok(project)
    }
    fn extract_footprint(board: &str) -> Result<&str, String> {
        let start = board.find("(footprint ").ok_or("no exported footprint")?;
        let mut depth = 0;
        let mut quote = false;
        let mut escape = false;
        for (offset, c) in board[start..].char_indices() {
            if escape {
                escape = false;
                continue;
            }
            if quote && c == '\\' {
                escape = true;
                continue;
            }
            if c == '"' {
                quote = !quote;
            }
            if quote {
                continue;
            }
            if c == '(' {
                depth += 1;
            } else if c == ')' {
                depth -= 1;
                if depth == 0 {
                    return Ok(&board[start..start + offset + 1]);
                }
            }
        }
        Err("unclosed exported footprint".into())
    }
    fn real_dip_project() -> Result<Project, String> {
        let mut project = real_library_project()?;
        let definition = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/lm358.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "LM358")
        .ok_or("fixture LM358 missing")?;
        let footprint = pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/DIP-8_W7.62mm.kicad_mod"
        ))
        .map_err(|e| e.to_string())?;
        let c = &mut project.components[0];
        c.reference = "U1".into();
        c.value = "LM358".into();
        c.pins = definition
            .pins
            .iter()
            .filter(|p| p.body_style <= 1)
            .map(|p| pcbcraft_doc::Pin {
                number: p.number.clone(),
                name: p.name.clone(),
                offset: p.position,
                net: None,
                electrical_type: p.electrical_type.clone(),
                direction: Some(p.angle),
                unit: p.unit,
                appearances: vec![],
            })
            .collect();
        c.library_symbol = Some(pcbcraft_doc::LibrarySymbol {
            library: "Amplifier_Operational".into(),
            unit: 1,
            definition,
        });
        c.units = vec![
            pcbcraft_doc::SymbolUnitPlacement {
                unit: 2,
                position: Point::new(40.0, 20.0),
                rotation: 90.0,
            },
            pcbcraft_doc::SymbolUnitPlacement {
                unit: 3,
                position: Point::new(60.0, 20.0),
                rotation: 0.0,
            },
        ];
        project.board.footprints[0].pads = footprint
            .pads
            .iter()
            .map(|p| pcbcraft_doc::Pad {
                number: p.number.clone(),
                offset: p.position,
                diameter: p.size.x.min(p.size.y),
                net: None,
                castellated: None,
                geometry: Some(p.clone()),
            })
            .collect();
        c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "Package_DIP".into(),
            definition: footprint,
        });
        project.validate()?;
        Ok(project)
    }
    #[test]
    fn through_hole_export_preserves_drills_layers_and_offset_slots() -> Result<(), String> {
        let mut project = real_dip_project()?;
        project.board.footprints[0].rotation = 90.0;
        // A slot with a local offset tests metadata beyond the circular DIP fixture.
        let slot = pcbcraft_library::Drill {
            size: Point::new(0.8, 0.5),
            offset: Point::new(0.1, 0.0),
        };
        let c = &mut project.components[0];
        let source = c.library_footprint.as_mut().ok_or("no footprint")?;
        source.definition.pads[0].drill = Some(slot.clone());
        project.board.footprints[0].pads[0].geometry = Some(source.definition.pads[0].clone());
        let board = kicad_board(&project)?;
        assert!(board.contains("(attr through_hole)"));
        assert!(board.contains("(drill oval 0.8 0.5 (offset 0.1 0))"));
        let exported = pcbcraft_library::read_footprint(extract_footprint(&board)?)
            .map_err(|e| e.to_string())?;
        assert_eq!(exported.pads.len(), 8);
        assert!(
            exported
                .pads
                .iter()
                .all(|p| p.pad_type == "thru_hole" && p.layers == vec!["*.Cu", "*.Mask"])
        );
        assert_eq!(exported.pads[0].drill, Some(slot));
        assert_eq!(exported.pads[0].rotation, 90.0);
        Ok(())
    }
    #[test]
    fn dip_reference_and_value_are_outside_actual_footprint_bounds() -> Result<(), String> {
        let mut project = real_dip_project()?;
        project.board.footprints[0].rotation = 90.0;
        let f = &project.board.footprints[0];
        let (min, max) = footprint_bounds(&project, f);
        let x = (min.x + max.x) / 2.0;
        let board = kicad_board(&project)?;
        assert!(board.contains(&format!(
            "(property \"Reference\" \"U1\" (at {x} {} 90)",
            min.y - 1.2
        )));
        assert!(board.contains(&format!(
            "(property \"Value\" \"LM358\" (at {x} {} 90)",
            max.y + 1.2
        )));
        assert!(
            max.y > 7.62,
            "DIP8 geometry extends beyond generic 2.5mm value location"
        );
        let exported = pcbcraft_library::read_footprint(extract_footprint(&board)?)
            .map_err(|e| e.to_string())?;
        let original = project.components[0]
            .library_footprint
            .as_ref()
            .ok_or("missing footprint")?;
        let mut graphics = original.definition.graphics.clone();
        for g in &mut graphics {
            if let pcbcraft_library::Graphic::Text { angle, .. } = g {
                *angle += 90.0;
            }
        }
        assert_eq!(
            exported.graphics, graphics,
            "property placement must not alter library artwork"
        );
        Ok(())
    }
    #[test]
    fn all_symbol_units_and_drilled_holes_appear_in_previews() -> Result<(), String> {
        let project = real_dip_project()?;
        let views = project.components[0].schematic_views();
        assert_eq!(views.len(), 3);
        let schematic = svg(&project, "schematic")?;
        assert!(schematic.contains("translate(40 20) rotate(-90)"));
        assert!(schematic.contains("translate(60 20)"));
        for view in views {
            assert!(schematic.contains(&format!("{} ·", escape(&view.reference))));
        }
        assert!(!preview_png(&project, "schematic")?.is_empty());
        let pcb = svg(&project, "pcb")?;
        assert_eq!(pcb.matches("data-drill=").count(), 8);
        let image = image::load_from_memory(&preview_png(&project, "pcb")?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        let scale = (880.0 / project.board.width).min(560.0 / project.board.height);
        let x = (60.0 + 10.0 * scale).round() as u32;
        let y = (60.0 + 10.0 * scale).round() as u32;
        assert_eq!(image.get_pixel(x, y).0, [19, 28, 41]);
        assert_eq!(
            image.get_pixel(x + (0.65 * scale) as u32, y).0,
            [230, 194, 125]
        );
        Ok(())
    }
    #[test]
    fn shared_physical_pin_is_rendered_only_on_primary_unit() -> Result<(), String> {
        let mut project = real_library_project()?;
        let mut definition = project.components[0]
            .library_symbol
            .as_ref()
            .ok_or("no symbol")?
            .definition
            .clone();
        definition.pins[1].unit = 2;
        let mut common = definition.pins[0].clone();
        common.number = "C".into();
        common.name = "Common".into();
        common.unit = 0;
        common.position = Point::new(-20.0, 0.0);
        common.angle = 0.0;
        definition.pins.push(common);
        project.components[0] = pcbcraft_doc::library_component(
            definition,
            "test".into(),
            1,
            "X1".into(),
            Point::new(20.0, 20.0),
            None,
        )?;
        project.board.footprints.clear();
        project.validate()?;
        let schematic = svg(&project, "schematic")?;
        assert_eq!(
            schematic.matches(">C</text>").count(),
            1,
            "unit0 pin is one physical pin in primary unit, not a ghost pin in every view"
        );
        Ok(())
    }
    #[test]
    fn actual_footprint_export_preserves_geometry_layers_and_rotation() -> Result<(), String> {
        let mut project = real_library_project()?;
        project.board.footprints[0].rotation = 90.0;
        let board = kicad_board(&project)?;
        assert!(!board.contains("(start -3.4 -1.4)"));
        assert!(board.contains("(35 \"F.Paste\" user)"));
        let exported = pcbcraft_library::read_footprint(extract_footprint(&board)?)
            .map_err(|e| e.to_string())?;
        assert_eq!(exported.name, "Resistor_SMD:R_0805_2012Metric");
        let original = project.components[0]
            .library_footprint
            .as_ref()
            .ok_or("no embedded footprint")?;
        assert_eq!(exported.pads.len(), original.definition.pads.len());
        for (actual, expected) in exported.pads.iter().zip(&original.definition.pads) {
            assert_eq!(actual.number, expected.number);
            assert_eq!(actual.shape, expected.shape);
            assert_eq!(actual.size, expected.size);
            assert_eq!(actual.position, expected.position);
            assert_eq!(actual.layers, expected.layers);
            assert_eq!(actual.roundrect_ratio, expected.roundrect_ratio);
            assert_eq!(actual.rotation, expected.rotation + 90.0);
        }
        let mut expected_graphics = original.definition.graphics.clone();
        for graphic in &mut expected_graphics {
            if let pcbcraft_library::Graphic::Text { angle, .. } = graphic {
                *angle += 90.0;
            }
        }
        assert_eq!(exported.graphics, expected_graphics);
        let native = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        let restored: Project = serde_json::from_str(&native).map_err(|e| e.to_string())?;
        restored.validate()?;
        assert_eq!(restored, project);
        Ok(())
    }
    #[test]
    fn project_footprint_export_uses_embedded_name_without_external_nickname() -> Result<(), String>
    {
        let mut project = real_library_project()?;
        let footprint = project.components[0]
            .library_footprint
            .as_mut()
            .ok_or("missing footprint")?;
        footprint.library = "project".into();
        footprint.definition.name = "Edited0805".into();
        let board = kicad_board(&project)?;
        let exported = pcbcraft_library::read_footprint(extract_footprint(&board)?)
            .map_err(|e| e.to_string())?;
        assert_eq!(exported.name, "pcbcraft_Edited0805");
        assert!(!board.contains("project:Edited0805"));
        assert_eq!(exported.pads.len(), 2);
        Ok(())
    }
    #[test]
    fn drawn_wires_render_in_the_schematic_preview_without_components() -> Result<(), String> {
        let mut project = Project::default();
        project.drawn_wires.push(pcbcraft_doc::DrawnWire {
            id: 1,
            net: None,
            points: vec![
                Point::new(10.0, 10.0),
                Point::new(20.0, 10.0),
                Point::new(20.0, 20.0),
            ],
        });
        project.validate()?;
        let schematic = svg(&project, "schematic")?;
        assert!(
            schematic.contains("points=\"10,10 20,10 20,20\""),
            "drawn wire vertices must render in order"
        );
        Ok(())
    }
    #[test]
    fn rotated_board_text_carries_its_angle_in_the_pcb_preview() -> Result<(), String> {
        let mut project = Project::default();
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 1,
            text: "Acme Labs".into(),
            position: Point::new(10.0, 5.0),
            size: 2.0,
            layer: pcbcraft_doc::Layer::Front,
            rotation: 90.0,
            component: None,
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 2,
            text: "Rev B".into(),
            position: Point::new(30.0, 5.0),
            size: 1.0,
            layer: pcbcraft_doc::Layer::Back,
            rotation: 0.0,
            component: None,
        });
        project.validate()?;
        let pcb = svg(&project, "pcb")?;
        assert!(
            pcb.contains("<text x=\"10\" y=\"5\" font-size=\"2\" fill=\"#dbe7f2\" dominant-baseline=\"text-before-edge\" transform=\"rotate(-90 10 5)\">Acme Labs</text>"),
            "a turned label must render with its angle about the anchor"
        );
        assert!(
            pcb.contains("<text x=\"30\" y=\"5\" font-size=\"1\" fill=\"#9ec5ff\">Rev B</text>"),
            "an upright label keeps the plain form"
        );
        Ok(())
    }
    fn project_with_rotated_graphic_text(
        layer: &str,
        rotation: f64,
        text: &str,
    ) -> Result<Project, String> {
        let mut project = Project::default();
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 1,
            layer: layer.into(),
            shape: "text".into(),
            points: vec![Point::new(10.0, 5.0)],
            width: 2.0,
            text: text.into(),
            rotation,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.validate()?;
        Ok(project)
    }
    #[test]
    fn board_text_at_ninety_degrees_appears_rotated_in_svg() -> Result<(), String> {
        let project = project_with_rotated_graphic_text("board", 90.0, "EDGE")?;
        let pcb = svg(&project, "pcb")?;
        assert!(
            pcb.contains(
                "<text x=\"10\" y=\"5\" font-size=\"2\" dominant-baseline=\"text-before-edge\" transform=\"rotate(-90 10 5)\">EDGE</text>"
            ),
            "a turned board drawing must match the canvas turn about its anchor"
        );
        Ok(())
    }
    #[test]
    fn board_text_at_ninety_degrees_appears_rotated_in_pdf() -> Result<(), String> {
        let project = project_with_rotated_graphic_text("board", 90.0, "EDGE")?;
        let pdf_bytes = pdf_document(&project, "pcb")?;
        let pdf = String::from_utf8_lossy(&pdf_bytes);
        assert!(
            pdf.contains("0.000 1.000 -1.000 0.000") && pdf.contains("(EDGE)"),
            "a turned board drawing must set a ninety degree text matrix at the anchor"
        );
        Ok(())
    }
    #[test]
    fn schematic_text_at_ninety_degrees_appears_rotated_in_svg() -> Result<(), String> {
        let project = project_with_rotated_graphic_text("schematic", 90.0, "NOTE")?;
        let schematic = svg(&project, "schematic")?;
        assert!(
            schematic.contains(
                "<text x=\"10\" y=\"5\" font-size=\"2\" dominant-baseline=\"text-before-edge\" transform=\"rotate(90 10 5)\">NOTE</text>"
            ),
            "a turned sheet drawing must match the canvas turn about its anchor"
        );
        Ok(())
    }
    #[test]
    fn schematic_text_at_ninety_degrees_appears_rotated_in_pdf() -> Result<(), String> {
        let project = project_with_rotated_graphic_text("schematic", 90.0, "NOTE")?;
        let pdf_bytes = pdf_document(&project, "schematic")?;
        let pdf = String::from_utf8_lossy(&pdf_bytes);
        assert!(
            pdf.contains("0.000 -1.000 1.000 0.000") && pdf.contains("(NOTE)"),
            "a turned sheet drawing must set a ninety degree text matrix at the anchor"
        );
        Ok(())
    }
    #[test]
    fn rotated_text_svg_and_pdf_match_canvas_direction_and_anchor() -> Result<(), String> {
        for (layer, view, rotation, clockwise, matrix) in [
            (
                "board",
                "pcb",
                90.0_f64,
                -90.0_f64,
                "0.000 1.000 -1.000 0.000",
            ),
            (
                "schematic",
                "schematic",
                90.0_f64,
                90.0_f64,
                "0.000 -1.000 1.000 0.000",
            ),
        ] {
            let project = project_with_rotated_graphic_text(layer, rotation, "MARK")?;
            let vector = svg(&project, view)?;
            assert!(
                vector.contains("dominant-baseline=\"text-before-edge\"")
                    && vector.contains(&format!("transform=\"rotate({clockwise} 10 5)\"")),
                "{layer} SVG must hang text from the top-left anchor like the canvas"
            );
            let pdf_bytes = pdf_document(&project, view)?;
            let pdf = String::from_utf8_lossy(&pdf_bytes);
            let mut page = PdfPage::new();
            page.fit_project_view(&project, view);
            let anchor = Point::new(10.0, 5.0);
            let draw_anchor = page.design_anchor_on_page(&project, view, anchor);
            let (ax, ay) = page.user_at(draw_anchor);
            let ascent = 2.0 * PDF_TEXT_ASCENT_EM * PDF_K * page.plot_scale();
            let (sin_a, cos_a) = (-clockwise).to_radians().sin_cos();
            let tx = ax + sin_a * ascent;
            let ty = ay - cos_a * ascent;
            let tm = format!("{matrix} {} {} Tm", PdfPage::n(tx), PdfPage::n(ty),);
            assert!(
                pdf.contains(&tm) && pdf.contains("(MARK)"),
                "{layer} PDF must turn about the top-left anchor: expected {tm}"
            );
        }
        Ok(())
    }
    #[test]
    fn pdf_plain_text_stays_at_baseline_anchor() -> Result<(), String> {
        let mut page = PdfPage::new();
        page.fit(Point::new(0.0, 0.0), Point::new(50.0, 50.0));
        let at = Point::new(10.0, 20.0);
        page.text(at, 3.0, [0.0, 0.0, 0.0], "LBL")?;
        let (x, y) = page.at(at);
        assert!(
            page.ops
                .contains(&format!("{} {} Td (LBL)", PdfPage::n(x), PdfPage::n(y))),
            "plain PDF text must place the baseline at the anchor"
        );
        Ok(())
    }
    #[test]
    fn framed_schematic_pdf_turns_project_graphic_text() -> Result<(), String> {
        let mut project = project_with_rotated_graphic_text("schematic", 90.0, "NOTE")?;
        project.drawing_frame.enabled = true;
        project.drawing_frame.page_size = "A4".into();
        let pdf_bytes = pdf_document(&project, "schematic")?;
        let pdf = String::from_utf8_lossy(&pdf_bytes);
        assert!(
            pdf.contains("0.000 -1.000 1.000 0.000") && pdf.contains("(NOTE)"),
            "a framed schematic PDF must still rotate drawing text through the mapped plot page"
        );
        Ok(())
    }
    #[test]
    fn bound_board_text_resolves_component_tokens_in_the_previews() -> Result<(), String> {
        let mut project = real_library_project()?;
        project.components[0]
            .fields
            .push(pcbcraft_doc::ComponentField {
                key: "MPN".into(),
                value: "RC0805".into(),
            });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 90,
            text: "${REFERENCE} ${VALUE} ${MPN}".into(),
            position: Point::new(12.0, 12.0),
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            rotation: 0.0,
            component: Some(1),
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 91,
            text: "${FOOTPRINT} ${MYSTERY}".into(),
            position: Point::new(14.0, 12.0),
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            rotation: 0.0,
            component: Some(1),
        });
        project.validate()?;
        let pcb = svg(&project, "pcb")?;
        assert!(
            pcb.contains(">R1 1k RC0805</text>"),
            "a bound label resolves reference, value and custom fields"
        );
        assert!(
            pcb.contains(">R_0805_2012Metric ${MYSTERY}</text>"),
            "the footprint token resolves and an unknown token stays put"
        );
        let dxf = dxf_board(&project)?;
        assert!(
            dxf.contains("R1 1k RC0805"),
            "the drawing file carries the resolved string too"
        );
        let pdf = pdf_document(&project, "pcb")?;
        assert!(
            String::from_utf8_lossy(&pdf).contains("R1 1k RC0805"),
            "the PDF drawing carries the resolved string"
        );
        Ok(())
    }
    #[test]
    fn zones_render_in_the_pcb_previews() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            ..Default::default()
        });
        project.board.zones.push(pcbcraft_doc::CopperZone {
            id: 2,
            net: 1,
            layer: pcbcraft_doc::Layer::Front,
            outline: vec![
                Point::new(5.0, 5.0),
                Point::new(45.0, 5.0),
                Point::new(45.0, 25.0),
                Point::new(5.0, 25.0),
                Point::new(5.0, 5.0),
            ],
            cutouts: vec![vec![
                Point::new(30.0, 15.0),
                Point::new(40.0, 15.0),
                Point::new(40.0, 20.0),
                Point::new(30.0, 20.0),
                Point::new(30.0, 15.0),
            ]],
            filled: true,

            kind: None,

            pour: None,
            preserved: Default::default(),
        });
        project.validate()?;
        let pcb = svg(&project, "pcb")?;
        assert!(
            pcb.contains(
                "<polygon points=\"5 5 45 5 45 25 5 25 5 5\" fill=\"#f58d79\" fill-opacity=\"0.3\""
            ),
            "the zone outline must render as a filled copper polygon"
        );
        assert!(
            pcb.contains("<polygon points=\"30 15 40 15 40 20 30 20 30 15\" fill=\"none\""),
            "the zone cutout must render as an unfilled dashed outline"
        );
        let image = image::load_from_memory(&preview_png(&project, "pcb")?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        assert_eq!(
            image.get_pixel(500, 200).0,
            [245, 141, 121],
            "inside the zone the copper colour must be painted"
        );
        assert_eq!(
            image.get_pixel(700, 400).0,
            [25, 58, 54],
            "inside the zone cutout the substrate colour must show through"
        );
        assert_eq!(
            image.get_pixel(100, 600).0,
            [25, 58, 54],
            "outside the zone the board keeps its substrate colour"
        );
        Ok(())
    }
    #[test]
    fn inch_projects_export_imperial_fabrication_files() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 8,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 3,
            net: 8,
            start: Point::new(25.4, 25.4),
            end: Point::new(50.8, 25.4),
            width: 0.508,
            layer: pcbcraft_doc::Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 4,
            net: 8,
            position: Point::new(50.8, 25.4),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.unit = "inch".into();
        project.validate()?;
        let files = gerber_files(&project)?;
        let back = &files["pcb-B.Cu.gbr"];
        assert!(
            back.contains("MOIN*%"),
            "the format statement declares inches"
        );
        assert!(
            back.contains("X1000000Y1000000D02*"),
            "25.4 mm becomes exactly one inch, unmirrored on the back: {back}"
        );
        assert!(
            back.contains("C,0.020000*%"),
            "a 0.508 mm track is a 0.02 inch flash: {back}"
        );
        let drill = &files["pcb-Plated.drl"];
        assert!(
            drill.starts_with("M48\nPlated,1,2,PTH\nINCH\n"),
            "the drill header declares inches: {drill}"
        );
        assert!(
            drill.contains("T01C0.0118\n"),
            "a 0.3 mm bit is a 0.0118 inch bit"
        );
        assert!(
            drill.contains("X2.0000Y1.0000\n"),
            "the hit lands at exactly two inches by one inch: {drill}"
        );
        Ok(())
    }

    #[test]
    fn gerber_files_export_copper_outline_and_drills() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 8,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 3,
            net: 8,
            start: Point::new(10.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Back,
            arc: Default::default(),
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 4,
            net: 8,
            position: Point::new(30.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.board.zones.push(pcbcraft_doc::CopperZone {
            id: 5,
            net: 8,
            layer: pcbcraft_doc::Layer::Front,
            outline: vec![
                Point::new(5.0, 5.0),
                Point::new(45.0, 5.0),
                Point::new(45.0, 25.0),
                Point::new(5.0, 25.0),
                Point::new(5.0, 5.0),
            ],
            cutouts: vec![],
            filled: true,
            kind: Default::default(),
            pour: Default::default(),
            preserved: Default::default(),
        });
        project
            .board
            .cutouts
            .push(pcbcraft_doc::Cutout::circle(6, Point::new(46.0, 20.0), 2.0));
        let through_pad = pcbcraft_doc::Pad {
            number: "1".into(),
            offset: Point::new(0.0, 0.0),
            diameter: 1.6,
            net: None,
            geometry: Some(pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "thru_hole".into(),
                shape: "circle".into(),
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                size: Point::new(1.6, 1.6),
                layers: vec!["*.Cu".into(), "*.Mask".into()],
                drill: Some(pcbcraft_library::Drill {
                    size: Point::new(0.8, 0.8),
                    offset: Point::default(),
                }),
                roundrect_ratio: None,
                raw_source: String::new(),
                chamfer: Default::default(),
                polygon: Default::default(),
            }),
            castellated: Default::default(),
        };
        let embedded_pad = through_pad.geometry.as_ref().ok_or("pad geometry")?.clone();
        let mut pad2 = through_pad.clone();
        pad2.number = "2".into();
        pad2.offset = Point::new(2.0, 0.0);
        if let Some(g) = pad2.geometry.as_mut() {
            g.number = "2".into();
            g.position = Point::new(2.0, 0.0);
        }
        let mut embedded_pad2 = embedded_pad.clone();
        embedded_pad2.number = "2".into();
        embedded_pad2.position = Point::new(2.0, 0.0);
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            pads: vec![through_pad, pad2],
            locked: Default::default(),
            preserved: Default::default(),
            side: Default::default(),
        });
        project.components.push(pcbcraft_doc::Component {
            id: 1,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(20.0, 30.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(-1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: Some(180.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: Some(0.0),
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "ThroughHole".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "PAD-1.6".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![embedded_pad, embedded_pad2],
                    graphics: vec![],
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    model: Default::default(),
                    retained: Default::default(),
                    rules: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sheet: Default::default(),
            sourcing: Default::default(),
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        assert_eq!(
            files.keys().collect::<Vec<_>>(),
            vec![
                "README-fabrication.txt",
                "gerber-arc-report.txt",
                "pcb-B.Cmp.gbr",
                "pcb-B.Cu.gbr",
                "pcb-B.Mask.gbr",
                "pcb-B.Paste.gbr",
                "pcb-B.SilkS.gbr",
                "pcb-DrillMap.gbr",
                "pcb-Edge.gbr",
                "pcb-F.Cmp.gbr",
                "pcb-F.Cu.gbr",
                "pcb-F.Mask.gbr",
                "pcb-F.Paste.gbr",
                "pcb-F.SilkS.gbr",
                "pcb-NPTH.drl",
                "pcb-Plated.drl",
                "pcb-job.gbrjob",
            ]
        );
        let front = &files["pcb-F.Cu.gbr"];
        assert!(
            front.starts_with(
                "G04 front copper layer generated by PCBCraft *\n%TF.GenerationSoftware,Tangency Labs,PCBCraft*%\n"
            )
        );
        assert!(front.contains("%ADD10C,0.001000*%\n"), "zone fill aperture");
        assert!(
            front.contains("%ADD12C,0.600000*%\n"),
            "via copper aperture"
        );
        assert!(
            front.contains("C,1.6*%\n"),
            "through-hole pad aperture: {front}"
        );
        assert!(
            front.contains("D10*\nG36*\n")
                && front.contains("G37*\n")
                && front.contains("X5000000Y")
                && front.contains("X45000000Y"),
            "the poured zone must appear as a filled region spanning the zone: {front}"
        );
        assert!(
            front.contains("X30000000Y10000000D03*\n"),
            "the via must flash on the front layer"
        );
        assert!(
            front.contains("X2000000Y0D03*\n"),
            "the plated pad must flash on the front layer"
        );
        assert!(front.ends_with("M02*\n"));
        let back = &files["pcb-B.Cu.gbr"];
        assert!(
            back.contains("%FSLAX46Y46*%\n%MOMM*%\n"),
            "back layer states its coordinate format and unit"
        );
        assert!(
            back.contains("X30000000Y10000000D01*\n"),
            "the back track end keeps the design coordinate"
        );
        assert!(
            back.contains("X30000000Y10000000D03*\n"),
            "the via must flash on the back layer too"
        );
        let outline = &files["pcb-Edge.gbr"];
        assert!(
            outline.contains("X0Y0D02*\nX60000000Y0D01*\n"),
            "the board edge must be traced"
        );
        assert!(
            outline.contains("X44000000Y20000000D02*\nG02*\nX44000000Y20000000I2000000J0D01*\n"),
            "the circular cutout must trace a circle"
        );
        let drill = &files["pcb-Plated.drl"];
        assert!(drill.starts_with("M48\nPlated,1,2,PTH\nMETRIC\n"));
        assert!(!drill.contains("FMAT") && !drill.contains(",TZ"));
        assert!(drill.contains("T01C0.300\n"), "via drill tool");
        assert!(drill.contains("T02C0.800\n"), "pad drill tool");
        assert!(drill.contains("T01\nX30.000Y10.000\n"), "via hole hit");
        assert!(drill.contains("T02\nX0.000Y0.000\n"), "pad hole hit");
        assert!(drill.ends_with("M30\n"));
        Ok(())
    }

    #[test]
    fn gerber_files_round_trips_flash_and_draw_counts() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 8,
            name: "GND".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 3,
            net: 8,
            start: Point::new(10.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 4,
            net: 8,
            position: Point::new(30.0, 10.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        let mut total_d03 = 0usize;
        for (name, text) in &files {
            if !name.ends_with(".gbr") {
                continue;
            }
            let (writer_flashes, writer_draws) = count_flashes_and_draws(text)?;
            let layer = parse_gerber_layer(text, name)?;
            assert_eq!(layer.flash_count, writer_flashes, "flash count for {name}");
            assert_eq!(layer.draw_count, writer_draws, "draw count for {name}");
            let d03_lines = text
                .lines()
                .filter(|line| line.trim().ends_with("D03*"))
                .count();
            assert_eq!(
                d03_lines,
                layer.flashes.len(),
                "D03 lines should match parsed flashes for {name}"
            );
            total_d03 += d03_lines;
        }
        assert!(
            total_d03 > 0,
            "the export should include at least one D03 flash overall"
        );
        Ok(())
    }

    #[test]
    fn oval_drills_export_as_spanned_slots_following_pad_rotation() -> Result<(), String> {
        let mut project = Project::default();
        let oval_geometry = || pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "oval".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(0.8, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let oval_pad = |component: u64| pcbcraft_doc::Footprint {
            id: 10 + component,
            component,
            position: if component == 1 {
                Point::new(10.0, 10.0)
            } else {
                Point::new(30.0, 10.0)
            },
            rotation: if component == 1 { 0.0 } else { 90.0 },
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 1.6,
                net: None,
                geometry: Some(oval_geometry()),
                castellated: Default::default(),
            }],
            locked: Default::default(),
            preserved: Default::default(),
            side: Default::default(),
        };
        for id in 1..=2u64 {
            project.components.push(pcbcraft_doc::Component {
                id,
                reference: format!("J{id}"),
                value: "slot".into(),
                kind: "connector".into(),
                position: Point::new(10.0, 30.0),
                rotation: 0.0,
                pins: vec![pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(0.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                }],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Slots".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: "SLOT-1".into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![oval_geometry()],
                        graphics: vec![],
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        model: Default::default(),
                        retained: Default::default(),
                        rules: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sheet: Default::default(),
                sourcing: Default::default(),
            });
            project.board.footprints.push(oval_pad(id));
        }
        project.validate()?;
        let files = gerber_files(&project)?;
        let drill = &files["pcb-Rout.drl"];
        assert!(
            drill.contains("T01C0.500\n"),
            "one narrow tool carries both slots"
        );
        assert!(
            drill.contains("G00X9.850Y10.000\nM15\nG01X10.150Y10.000\nM16\n"),
            "an unrotated oval spans along x"
        );
        assert!(
            drill.contains("G00X30.000Y9.850\nM15\nG01X30.000Y10.150\nM16\n"),
            "a rotated footprint rotates its slot"
        );
        assert!(drill.ends_with("M30\n"));
        Ok(())
    }
    #[test]
    fn placement_text_lists_placed_parts_by_reference_with_side_and_rotation() -> Result<(), String>
    {
        let mut project = Project::default();
        let geometry = |number: &str, x: f64, back: bool| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: if back { "thru_hole" } else { "smd" }.into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: if back {
                vec![
                    "F.Cu".into(),
                    "B.Cu".into(),
                    "F.Mask".into(),
                    "B.Mask".into(),
                ]
            } else {
                vec!["F.Cu".into(), "F.Mask".into()]
            },
            drill: back.then(|| pcbcraft_library::Drill {
                size: Point::new(0.5, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let component =
            |id: u64, reference: &str, definition: &str, back: bool| pcbcraft_doc::Component {
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Test".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: definition.into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![geometry("1", -1.0, back), geometry("2", 1.0, back)],
                        graphics: vec![],
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        model: Default::default(),
                        retained: Default::default(),
                        rules: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sheet: Default::default(),
                sourcing: Default::default(),
            };
        let footprint = |id: u64, component: u64, x: f64, y: f64, rotation: f64, back: bool| {
            pcbcraft_doc::Footprint {
                id,
                component,
                position: Point::new(x, y),
                rotation,
                pads: vec![
                    pcbcraft_doc::Pad {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        diameter: 1.0,
                        net: None,
                        geometry: Some(geometry("1", -1.0, back)),
                        castellated: Default::default(),
                    },
                    pcbcraft_doc::Pad {
                        number: "2".into(),
                        offset: Point::new(1.0, 0.0),
                        diameter: 1.0,
                        net: None,
                        geometry: Some(geometry("2", 1.0, back)),
                        castellated: Default::default(),
                    },
                ],
                locked: Default::default(),
                preserved: Default::default(),
                side: Default::default(),
            }
        };
        project.components.push(component(1, "R5", "R0603", false));
        project.components.push(component(2, "U1", "SOIC-2", true));
        project
            .board
            .footprints
            .push(footprint(10, 1, 12.0, 8.0, 90.0, false));
        project
            .board
            .footprints
            .push(footprint(11, 2, 20.0, 15.0, -45.0, true));
        project.validate()?;
        let text = placement_text(&project)?;
        assert!(
            text.starts_with("File Format,ASCII,\n"),
            "a centroid file starts with its format line"
        );
        assert!(
            text.contains("SMT,THT,X,Y,Rotation,Side,Package\n"),
            "the column header names the fields"
        );
        let rows: Vec<&str> = text
            .lines()
            .filter(|l| l.starts_with("SMT,\"") || l.starts_with("THT,\""))
            .collect();
        assert_eq!(
            rows.first(),
            Some(&"SMT,\"R5\",12.000,8.000,90.0,T,\"R0603\""),
            "front parts carry their position, rotation and package"
        );
        assert_eq!(
            rows.last(),
            Some(&"THT,\"U1\",20.000,15.000,315.0,T,\"SOIC-2\""),
            "plated through-hole pads are listed as THT and the rotation wraps positive"
        );
        assert_eq!(rows.len(), 2, "one row per placed part");
        Ok(())
    }
    #[test]
    fn report_text_lists_parts_and_net_pins_under_a_board_summary() -> Result<(), String> {
        let mut project = Project {
            name: "LED indicator".into(),
            ..Default::default()
        };
        for (id, reference) in [(1, "R1"), (2, "D1")] {
            project.components.push(pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "2V".into(),
                kind: "led".into(),
                position: Point::new(10.0, 5.0),
                rotation: -90.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(7),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            });
        }
        project.nets.push(pcbcraft_doc::Net {
            id: 7,
            name: "SIG".into(),
            ..Default::default()
        });
        project.validate()?;
        let text = report_text(&project)?;
        assert!(
            text.starts_with("Design report for LED indicator\n"),
            "the report opens with the design name"
        );
        assert!(
            text.contains("Board: ") && text.contains("Counts: 2 components, 1 nets"),
            "the summary counts the design: {text}"
        );
        assert!(
            text.contains("D1,2V,-,10.000,5.000,270.0\nR1"),
            "parts sort by reference and the rotation wraps positive: {text}"
        );
        assert!(
            text.contains("SIG,\"D1.1 R1.1\"\n"),
            "the net lists every pin on it: {text}"
        );
        Ok(())
    }

    #[test]
    fn manufacturability_lines_name_layers_thickness_finish_and_blind_vias() -> Result<(), String> {
        let mut project = Project::default();
        project.board.thickness = 1.2;
        project.board.finish = "ENIG".into();
        project.validate()?;
        let lines = manufacturability_lines(&project);
        assert!(
            lines.iter().any(|l| l == "Board thickness: 1.200 mm"),
            "board thickness prints with three decimals: {:?}",
            lines
        );
        assert!(
            lines.iter().any(|l| l == "Surface finish: ENIG"),
            "surface finish prints when set: {:?}",
            lines
        );
        assert!(
            lines.iter().any(|l| l == "Blind or buried vias: none"),
            "no blind vias prints none: {:?}",
            lines
        );
        assert!(
            lines.iter().any(|l| l == "Copper layers: 2"),
            "default board has two copper layers: {:?}",
            lines
        );

        let mut four = Project::default();
        for i in 1..=4 {
            four.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: format!("L{i}"),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                ..Default::default()
            });
            if i < 4 {
                four.board.layer_records.push(pcbcraft_doc::LayerRecord {
                    name: format!("P{i}"),
                    kind: "prepreg".into(),
                    thickness: 0.2,
                    copper_role: None,
                    ..Default::default()
                });
            }
        }
        four.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "N1".into(),
            ..Default::default()
        });
        let via = pcbcraft_doc::Via {
            id: 10,
            net: 1,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: Some(
                pcbcraft_doc::Layer::from_index(0).unwrap_or(pcbcraft_doc::Layer::Front),
            ),
            to_layer: Some(pcbcraft_doc::Layer::from_index(1).unwrap_or(pcbcraft_doc::Layer::Back)),
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        };
        four.board.vias.push(via);
        four.validate()?;
        let lines2 = manufacturability_lines(&four);
        assert!(
            lines2.iter().any(|l| l == "Blind or buried vias: 1"),
            "one blind via prints the count: {:?}",
            lines2
        );
        assert!(
            lines2.iter().any(|l| l == "Copper layers: 4"),
            "four-layer board reports four copper layers: {:?}",
            lines2
        );
        Ok(())
    }

    #[test]
    fn cmp_text_lists_every_pad_and_connected_net_in_mils() -> Result<(), String> {
        let mut project = Project::default();
        let geometry = |number: &str, x: f64, back: bool| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: if back { "thru_hole" } else { "smd" }.into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: if back {
                vec![
                    "F.Cu".into(),
                    "B.Cu".into(),
                    "F.Mask".into(),
                    "B.Mask".into(),
                ]
            } else {
                vec!["F.Cu".into(), "F.Mask".into()]
            },
            drill: back.then(|| pcbcraft_library::Drill {
                size: Point::new(0.5, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let component =
            |id: u64, reference: &str, definition: &str, back: bool| pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(50),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Test".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: definition.into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![geometry("1", -1.0, back), geometry("2", 1.0, back)],
                        graphics: vec![],
                        model: None,
                        rules: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        retained: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            };
        let footprint = |id: u64, component: u64, x: f64, y: f64, rotation: f64, back: bool| {
            pcbcraft_doc::Footprint {
                id,
                component,
                position: Point::new(x, y),
                rotation,
                locked: None,
                pads: vec![
                    pcbcraft_doc::Pad {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        diameter: 1.0,
                        net: Some(50),
                        castellated: None,
                        geometry: Some(geometry("1", -1.0, back)),
                    },
                    pcbcraft_doc::Pad {
                        number: "2".into(),
                        offset: Point::new(1.0, 0.0),
                        diameter: 1.0,
                        net: None,
                        castellated: None,
                        geometry: Some(geometry("2", 1.0, back)),
                    },
                ],
                preserved: Default::default(),
                side: Default::default(),
            }
        };
        project.nets.push(pcbcraft_doc::Net {
            id: 50,
            name: "PWR".into(),
            private: false,
            target_length: None,
            length_tolerance: None,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
        });
        project.components.push(component(1, "R5", "R0603", false));
        project.components.push(component(2, "U1", "SOIC-2", true));
        project
            .board
            .footprints
            .push(footprint(10, 1, 12.0, 8.0, 0.0, false));
        project
            .board
            .footprints
            .push(footprint(11, 2, 20.0, 15.0, 0.0, true));
        project.validate()?;
        let text = cmp_text(&project)?;
        assert!(
            text.starts_with("$FILE\nTYPE:BOARD\nCODE:ASCII\n"),
            "a trace file starts with its header"
        );
        let pads: Vec<&str> = text.lines().filter(|l| l.starts_with("$CD ")).collect();
        assert_eq!(pads.len(), 4, "one line per placed pad");
        assert!(
            pads.contains(&"$CD R5\t1\t433\t315\t0\t1\t0"),
            "front pad one of R5 sits at 11 mm, 8 mm in whole mils: {pads:?}"
        );
        assert!(
            pads.iter()
                .any(|l| l.starts_with("$CD U1\t1\t") && l.contains("\t1\t")),
            "back-side pads carry the back layer code"
        );
        let net_line = text
            .lines()
            .find(|l| l.starts_with("PWR\t"))
            .ok_or("the named net is missing")?;
        assert!(
            net_line.starts_with("PWR\t2\t1\t1\t2\t1"),
            "the net lists both footprints' first pad: {net_line}"
        );
        assert!(
            text.ends_with("$NETS\n") || text.contains("$NETS"),
            "sections close"
        );
        assert_eq!(
            cmp_text(&Project::default()).err(),
            Some("board has no placed pads or connected nets to export".into()),
            "an empty board is rejected"
        );
        Ok(())
    }
    #[test]
    fn ipc2581_text_carries_nets_placement_and_copper_as_xml() -> Result<(), String> {
        let mut project = Project::default();
        let geometry = |number: &str, x: f64, back: bool| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: if back { "thru_hole" } else { "smd" }.into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: if back {
                vec![
                    "F.Cu".into(),
                    "B.Cu".into(),
                    "F.Mask".into(),
                    "B.Mask".into(),
                ]
            } else {
                vec!["F.Cu".into(), "F.Mask".into()]
            },
            drill: back.then(|| pcbcraft_library::Drill {
                size: Point::new(0.5, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let component =
            |id: u64, reference: &str, definition: &str, back: bool| pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(50),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Test".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: definition.into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![geometry("1", -1.0, back), geometry("2", 1.0, back)],
                        graphics: vec![],
                        model: None,
                        rules: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        retained: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            };
        let footprint =
            |id: u64, component: u64, x: f64, y: f64, back: bool| pcbcraft_doc::Footprint {
                id,
                component,
                position: Point::new(x, y),
                rotation: 0.0,
                locked: None,
                pads: vec![
                    pcbcraft_doc::Pad {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        diameter: 1.0,
                        net: Some(50),
                        castellated: None,
                        geometry: Some(geometry("1", -1.0, back)),
                    },
                    pcbcraft_doc::Pad {
                        number: "2".into(),
                        offset: Point::new(1.0, 0.0),
                        diameter: 1.0,
                        net: None,
                        castellated: None,
                        geometry: Some(geometry("2", 1.0, back)),
                    },
                ],
                preserved: Default::default(),
                side: Default::default(),
            };
        project.nets.push(pcbcraft_doc::Net {
            id: 50,
            name: "P&&R".into(),
            private: false,
            target_length: None,
            length_tolerance: None,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
        });
        project.components.push(component(1, "R5", "R0603", false));
        project.components.push(component(2, "U1", "SOIC-2", true));
        project
            .board
            .footprints
            .push(footprint(10, 1, 12.0, 8.0, false));
        project
            .board
            .footprints
            .push(footprint(11, 2, 20.0, 15.0, true));
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 20,
            net: 50,
            start: Point::new(11.0, 8.0),
            end: Point::new(19.0, 15.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 30,
            net: 50,
            position: Point::new(15.0, 11.0),
            diameter: 0.6,
            drill: 0.3,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 40,
            position: Point::new(2.0, 2.0),
            diameter: 3.0,
            end: Default::default(),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let text = ipc2581_text(&project)?;
        validate_ipc2581_document(&text)?;
        assert!(
            text.starts_with(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<IPC-2581 revision=\"C\""
            ),
            "the document opens as XML naming the standard"
        );
        assert!(
            text.contains("<LogicalNet name=\"P&amp;&amp;R\">"),
            "net names are escaped for XML"
        );
        assert!(
            text.contains("<PinRef componentRef=\"R5\" pin=\"1\"/>")
                && text.contains("<PinRef componentRef=\"U1\" pin=\"1\"/>"),
            "the net lists the pins that share it"
        );
        let u1 = text
            .lines()
            .position(|l| l.starts_with("<Component refDes=\"U1\" packageRef="))
            .ok_or("U1 is not placed")?;
        assert!(
            text.lines()
                .nth(u1 + 1)
                .is_some_and(|l| l == "<Location x=\"20.000000\" y=\"15.000000\"/>"),
            "placed parts carry their reference, package and position"
        );
        assert!(
            text.contains("<Set net=\"P&amp;&amp;R\">")
                && text.contains("<PolyBegin x=\"11.000000\" y=\"8.000000\"/>"),
            "front copper is listed with its net"
        );
        assert!(
            text.contains("platingStatus=\"VIA\"") && text.contains("diameter=\"0.300000\""),
            "the plated via is a hole"
        );
        assert!(
            text.contains("diameter=\"3.000000\" platingStatus=\"NONPLATED\""),
            "the unplated mounting hole is marked unplated"
        );
        assert!(
            text.contains("<LayerFeature layerRef=\"F.Cu\">")
                && text.contains("<Layer name=\"F.Cu\" layerFunction=\"SIGNAL\"")
                && text.contains("<Layer name=\"B.Cu\" layerFunction=\"SIGNAL\""),
            "both copper layers are declared and the routed one carries its features"
        );
        assert!(
            text.ends_with("</IPC-2581>\n"),
            "the document closes cleanly"
        );
        Ok(())
    }

    fn ipc2581_attr(line: &str, name: &str) -> Result<f64, String> {
        let needle = format!("{name}=\"");
        let start = line
            .find(&needle)
            .ok_or_else(|| format!("missing {name}"))?;
        let rest = &line[start + needle.len()..];
        let end = rest.find('"').ok_or_else(|| format!("unclosed {name}"))?;
        rest[..end].parse().map_err(|_| format!("invalid {name}"))
    }

    /// Length of the first routed polyline of the exchange file: straight steps
    /// by chord, curved steps by the arc from the recorded centre and direction.
    fn ipc2581_exported_track_length_mm(text: &str) -> Result<f64, String> {
        let start = text.find("<Polyline>").ok_or("no track in export")?;
        let end = text[start..]
            .find("</Polyline>")
            .ok_or("polyline is unclosed")?
            + start;
        let mut at: Option<Point> = None;
        let mut length = 0.0;
        for line in text[start..end].lines() {
            if line.starts_with("<PolyBegin ") {
                at = Some(Point::new(
                    ipc2581_attr(line, "x")?,
                    ipc2581_attr(line, "y")?,
                ));
            } else if line.starts_with("<PolyStepSegment ") || line.starts_with("<PolyStepCurve ") {
                let from = at.ok_or("a step comes before the polyline begins")?;
                let to = Point::new(ipc2581_attr(line, "x")?, ipc2581_attr(line, "y")?);
                if line.starts_with("<PolyStepCurve ") {
                    let center = Point::new(
                        ipc2581_attr(line, "centerX")?,
                        ipc2581_attr(line, "centerY")?,
                    );
                    let clockwise = line.contains("clockwise=\"true\"");
                    let radius = from.distance(center);
                    if !pcbcraft_geom::positive(radius) {
                        return Err("arc radius is missing".into());
                    }
                    let a0 = (from.y - center.y).atan2(from.x - center.x);
                    let a1 = (to.y - center.y).atan2(to.x - center.x);
                    let mut sweep = a1 - a0;
                    if clockwise {
                        while sweep >= 0.0 {
                            sweep -= std::f64::consts::TAU;
                        }
                    } else {
                        while sweep <= 0.0 {
                            sweep += std::f64::consts::TAU;
                        }
                    }
                    length += radius * sweep.abs();
                } else {
                    length += from.distance(to);
                }
                at = Some(to);
            }
        }
        if at.is_none() {
            return Err("polyline track needs at least two vertices".into());
        }
        Ok(length)
    }

    #[test]
    fn ipc2581_text_keeps_arc_track_length_within_one_micrometre() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "ARC".into(),
            ..Default::default()
        });
        let track = pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(15.0, 12.0)),
            preserved: Default::default(),
        };
        project.board.tracks.push(track.clone());
        project.validate()?;
        let arc = track.curve().ok_or("track has no arc")?;
        let text = ipc2581_text(&project)?;
        assert!(
            text.contains(&format!("centerX=\"{:.6}\"", arc.center.x))
                && text.contains(&format!("centerY=\"{:.6}\"", arc.center.y))
                && text.contains("clockwise=\"true\""),
            "the exchange file keeps the arc centre and sweep direction"
        );
        let exported = ipc2581_exported_track_length_mm(&text)?;
        let expected = track.length();
        assert!(
            (exported - expected).abs() <= 0.001,
            "re-read length {exported} mm should match the arc {expected} mm"
        );
        Ok(())
    }

    #[test]
    fn a_newcomer_exports_a_curved_board_and_finds_the_arc_in_the_assembly_file()
    -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(5.0, 5.0),
            end: Point::new(15.0, 5.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(10.0, 8.0)),
            preserved: Default::default(),
        });
        project.validate()?;
        let assembly = ipc2581_text(&project)?;
        assert!(
            assembly.contains("<PolyStepCurve ") && assembly.contains("centerX="),
            "the assembly exchange lists the curved track as an arc"
        );
        assert!(
            assembly.contains("<LayerFeature layerRef=\"F.Cu\">"),
            "front copper stays in the assembly layer section"
        );
        Ok(())
    }

    #[test]
    fn idf_board_carries_size_and_placed_footprints_for_mechanical_tools() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 60.0;
        project.board.height = 40.0;
        let geometry = |number: &str, x: f64| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "R5".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(-1.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "TEST_ONE".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![geometry("1", -1.0)],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 2,
            reference: "U1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(20.0, 10.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(-1.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "TEST_ONE".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![geometry("1", 0.0)],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 10,
            component: 1,
            position: Point::new(12.5, 8.25),
            rotation: 90.0,
            locked: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(-1.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(geometry("1", -1.0)),
            }],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 11,
            component: 2,
            position: Point::new(30.0, 20.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(geometry("1", 0.0)),
            }],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.validate()?;
        let text = idf_board(&project)?;
        let library = idf_library(&project)?;
        assert!(
            text.starts_with(".HEADER\nBOARD_FILE 3.0"),
            "a mechanical drawing declares IDF 3.0 in millimetres"
        );
        assert!(
            text.contains(".BOARD_OUTLINE ECAD\n") && text.contains("0 60.000 0.000 0.0\n"),
            "the board outline size is carried"
        );
        assert!(
            text.contains("TEST_ONE Test/TEST_ONE R5\n12.500 8.250 0.000 90.000 TOP PLACED\n"),
            "front parts list position, side and rotation by footprint name"
        );
        assert!(
            text.contains("TEST_ONE Test/TEST_ONE U1\n30.000 20.000 0.000 0.000 TOP PLACED\n"),
            "every part is listed in placement order"
        );
        assert_eq!(
            library.matches(".ELECTRICAL").count(),
            1,
            "one library outline"
        );
        assert!(
            library.contains("TEST_ONE Test/TEST_ONE MM 1.500"),
            "library height defaults match component bodies export"
        );
        assert!(text.ends_with(".END_PLACEMENT\n"), "the board file closes");
        assert_eq!(
            idf_board(&Project::default()).err(),
            Some("board has no placed footprints to export".into()),
            "an empty board is rejected"
        );
        Ok(())
    }

    #[test]
    fn idf_pair_lists_each_footprint_once_and_board_references_names() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 60.0;
        project.board.height = 40.0;
        let geometry = |number: &str, x: f64| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        };
        for (id, reference, pad_x) in [(1, "R5", -1.0), (2, "U1", 0.0)] {
            project.components.push(pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(-1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                }],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Test".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: "TEST_ONE".into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![geometry("1", pad_x)],
                        graphics: vec![],
                        model: None,
                        rules: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        retained: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            });
        }
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 10,
            component: 1,
            position: Point::new(12.5, 8.25),
            rotation: 90.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(-1.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(geometry("1", -1.0)),
            }],
            preserved: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 11,
            component: 2,
            position: Point::new(30.0, 20.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(geometry("1", 0.0)),
            }],
            preserved: Default::default(),
        });
        project.validate()?;
        let library = idf_library(&project)?;
        assert_eq!(
            library.matches(".ELECTRICAL\n").count(),
            1,
            "two instances of the same footprint share one library outline"
        );
        assert!(
            library.contains("TEST_ONE Test/TEST_ONE MM 1.500\n"),
            "the library entry uses the shared geometry name, part id and default body height"
        );
        let board = idf_board(&project)?;
        assert!(
            board.contains("TEST_ONE Test/TEST_ONE R5\n")
                && board.contains("TEST_ONE Test/TEST_ONE U1\n"),
            "the board references the library geometry for every placement"
        );
        Ok(())
    }
    #[test]
    fn fiducial_marks_travel_in_the_pick_and_place_export() -> Result<(), String> {
        let mut project = Project::default();
        project.board.fiducials.extend([
            pcbcraft_doc::Fiducial {
                id: 901,
                position: Point::new(2.0, 3.0),
                diameter: 1.0,
                layer: pcbcraft_doc::Layer::Front,
            },
            pcbcraft_doc::Fiducial {
                id: 902,
                position: Point::new(58.0, 37.0),
                diameter: 1.2,
                layer: pcbcraft_doc::Layer::Back,
            },
        ]);
        let text = placement_text(&project)?;
        assert!(
            text.contains("SMT,\"FID01\",2.000,3.000,0.0,T,\"FIDUCIAL\""),
            "the front mark is listed as a top-side fiducial"
        );
        assert!(
            text.contains("SMT,\"FID02\",58.000,37.000,0.0,B,\"FIDUCIAL\""),
            "the back mark is listed on the bottom side"
        );
        Ok(())
    }

    #[test]
    fn specctra_dsn_carries_nets_placements_tracks_vias_and_keepouts() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.extend([
            pcbcraft_doc::Net {
                id: 5,
                name: "GND".into(),
                ..Default::default()
            },
            pcbcraft_doc::Net {
                id: 9,
                name: "SIG".into(),
                ..Default::default()
            },
        ]);
        project.net_classes.push(pcbcraft_doc::NetClass {
            id: 11,
            name: "POWER".into(),
            clearance: 0.4,
            width: 0.6,
            min_width: None,
            max_width: None,
            target_length: None,
            length_tolerance: None,
            nets: vec![5],
            backdrill: Default::default(),
            corner_radius: Default::default(),
            current: Default::default(),
            fast: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            max_stub: Default::default(),
            max_vias: Default::default(),
            min_radius: Default::default(),
            pair_gap: Default::default(),
            pair_width: Default::default(),
            profile: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            rise_time: Default::default(),
            target_impedance: Default::default(),
            temperature_rise: Default::default(),
            via_diameter: Default::default(),
            via_drill: Default::default(),
            working_voltage: Default::default(),
        });
        let component =
            |id: u64, reference: &str, nets: [Option<u64>; 2]| pcbcraft_doc::Component {
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: ["1", "2"]
                    .iter()
                    .map(|number| pcbcraft_doc::Pin {
                        number: (*number).into(),
                        name: String::new(),
                        offset: Point::default(),
                        net: nets[if *number == "1" { 0 } else { 1 }],
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    })
                    .collect(),
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sheet: Default::default(),
                sourcing: Default::default(),
            };
        project
            .components
            .push(component(1, "R1", [Some(9), Some(5)]));
        project.components.push(component(2, "R2", [Some(9), None]));
        let pad = |number: &str, x: f64, y: f64, net: Option<u64>| pcbcraft_doc::Pad {
            number: number.into(),
            offset: Point::new(x, y),
            diameter: 0.6,
            net,
            castellated: None,
            geometry: None,
        };
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 3,
            component: 1,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pad("1", -1.0, 0.0, Some(9)), pad("2", 1.0, 0.0, Some(5))],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 4,
            component: 2,
            position: Point::new(30.0, 10.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pad("1", -1.0, 0.0, Some(9)), pad("2", 1.0, 0.0, None)],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 6,
            net: 9,
            start: Point::new(11.0, 10.0),
            end: Point::new(29.0, 10.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 7,
            net: 9,
            position: Point::new(20.0, 15.0),
            diameter: 0.6,
            drill: 0.3,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.board.rule_areas.push(pcbcraft_doc::RuleArea {
            id: 8,
            name: None,
            net: None,
            layer: None,
            clearance: 0.5,
            region: pcbcraft_doc::RuleRegion {
                x: 5.0,
                y: 5.0,
                width: 10.0,
                height: 8.0,
            },
            footprint_ref: Default::default(),
            forbid: Default::default(),
            keepout: Default::default(),
            max_height: Default::default(),
            profile: Default::default(),
        });
        let dsn = specctra_dsn(&project)?;
        assert!(
            dsn.starts_with("(PCB \""),
            "the file is an s-expression PCB"
        );
        assert!(dsn.contains("(resolution 1000.0 1000.0)"));
        assert!(
            dsn.contains("(net 2 \"SIG\" (pins \"R1\".\"1\" \"R2\".\"1\"))"),
            "nets list their pins by reference and pad number"
        );
        assert!(dsn.contains("(netclass \"POWER\" (use \"POWER\"))"));
        assert!(
            dsn.contains("(classpath \"POWER\" (circuit (minClearance 400)"),
            "classes carry their clearance in micrometres"
        );
        assert!(
            dsn.contains("(component (name \"R1\") (place (type fixed) (side top) (rotate 0.0) (at (10000 10000))))"),
            "components are placed with fixed type"
        );
        assert!(
            dsn.contains("(pin (name \"R1\".\"1\") (length 0) (at (9000 10000))"),
            "pads land at their world position"
        );
        assert!(
            dsn.contains(
                "(wire (path (net 2) (layer F.Cu) (width 300) (11000 10000) (29000 10000)))"
            ),
            "tracks become net-carrying wires"
        );
        assert!(dsn.contains("(via (net 2) (type VIA) (at (20000 15000)))"));
        assert!(
            dsn.contains("(polygon (layer BOARD_BOUNDARY) (net 0) (path (0 0) (60000 0) (60000 40000) (0 40000)))"),
            "the board edge closes the boundary"
        );
        assert!(
            dsn.contains("(keepout (layer F.Cu) (net 0) (rect (5000 5000) (15000 13000)))")
                && dsn.contains("(keepout (layer B.Cu) (net 0) (rect (5000 5000) (15000 13000)))"),
            "rule areas become keepouts on both copper layers"
        );
        Ok(())
    }

    #[test]
    fn specctra_dsn_places_inner_tracks_on_their_copper_layer() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records.extend([
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                copper_weight_oz: Default::default(),
                df: Default::default(),
                dk: Default::default(),
                foil: Default::default(),
                function: Default::default(),
                linked_copper: Default::default(),
                material: Default::default(),
                polarity: Default::default(),
                side: Default::default(),
                thickness_tol_pct: Default::default(),
            },
            pcbcraft_doc::LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                thickness: 0.017,
                copper_role: None,
                copper_weight_oz: Default::default(),
                df: Default::default(),
                dk: Default::default(),
                foil: Default::default(),
                function: Default::default(),
                linked_copper: Default::default(),
                material: Default::default(),
                polarity: Default::default(),
                side: Default::default(),
                thickness_tol_pct: Default::default(),
            },
            pcbcraft_doc::LayerRecord {
                name: "In2.Cu".into(),
                kind: "copper".into(),
                thickness: 0.017,
                copper_role: None,
                copper_weight_oz: Default::default(),
                df: Default::default(),
                dk: Default::default(),
                foil: Default::default(),
                function: Default::default(),
                linked_copper: Default::default(),
                material: Default::default(),
                polarity: Default::default(),
                side: Default::default(),
                thickness_tol_pct: Default::default(),
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                copper_weight_oz: Default::default(),
                df: Default::default(),
                dk: Default::default(),
                foil: Default::default(),
                function: Default::default(),
                linked_copper: Default::default(),
                material: Default::default(),
                polarity: Default::default(),
                side: Default::default(),
                thickness_tol_pct: Default::default(),
            },
        ]);
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 2,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::default(),
                net: Some(1),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 3,
            component: 2,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 0.6,
                net: Some(1),
                castellated: None,
                geometry: None,
            }],
            preserved: Default::default(),
            side: Default::default(),
        });
        let inner = pcbcraft_doc::Layer::from_index(1).map_err(|e| e.to_string())?;
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 4,
            net: 1,
            start: Point::new(11.0, 10.0),
            end: Point::new(29.0, 10.0),
            width: 0.3,
            layer: inner,
            arc: None,
            preserved: Default::default(),
        });
        project.validate().map_err(|e| e.to_string())?;
        let dsn = specctra_dsn(&project)?;
        assert!(
            dsn.contains("(layer \"signal\" \"In1.Cu\" (circuit (minClearance "),
            "structure lists every copper layer from the stackup"
        );
        assert!(
            dsn.contains(
                "(wire (path (net 1) (layer In1.Cu) (width 300) (11000 10000) (29000 10000)))"
            ),
            "inner tracks land on the stack layer name, not only on outer copper"
        );
        assert!(
            !dsn.contains(
                "(wire (path (net 1) (layer F.Cu) (width 300) (11000 10000) (29000 10000)))"
            ),
            "the inner track must not be forced onto the top layer"
        );
        Ok(())
    }

    #[test]
    fn two_layer_example_exchange_exports_stay_byte_stable() -> Result<(), String> {
        let path =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/dual-amplifier.pcbcraft");
        let project = load(&path)?;
        project.validate().map_err(|e| e.to_string())?;
        assert_eq!(project.copper_layer_count(), 2);
        let hyperlynx = hyperlynx_csv(&project)?;
        let gencad = gencad_text(&project)?;
        let dsn = specctra_dsn(&project)?;
        assert!(
            !hyperlynx.contains("# layer "),
            "two-layer hyperlynx export stays a plain net list"
        );
        assert!(
            !gencad.contains("%H\t") && !gencad.contains("%T\t"),
            "two-layer gencad export keeps the legacy record layout"
        );
        assert!(
            dsn.contains("(layer \"signal\" \"F.Cu\" (circuit (minClearance ")
                && dsn.contains("(layer \"signal\" \"B.Cu\" (circuit (minClearance "),
            "two-layer autorouter export still names the outer copper pair"
        );
        Ok(())
    }

    #[test]
    fn ipc356_netlist_orders_pads_by_net_and_prints_fixed_columns() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.extend([
            pcbcraft_doc::Net {
                id: 5,
                name: "GND".into(),
                ..Default::default()
            },
            pcbcraft_doc::Net {
                id: 9,
                name: "SIG".into(),
                ..Default::default()
            },
        ]);
        let component =
            |id: u64, reference: &str, nets: [Option<u64>; 2]| pcbcraft_doc::Component {
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: ["1", "2"]
                    .iter()
                    .map(|number| pcbcraft_doc::Pin {
                        number: (*number).into(),
                        name: String::new(),
                        offset: Point::default(),
                        net: nets[if *number == "1" { 0 } else { 1 }],
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    })
                    .collect(),
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                sourcing: Default::default(),
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            };
        project.components.push(component(1, "R2", [None, Some(9)]));
        project
            .components
            .push(component(2, "R1", [Some(5), Some(9)]));
        let pad = |number: &str, x: f64, y: f64, net: Option<u64>| pcbcraft_doc::Pad {
            number: number.into(),
            offset: Point::new(x, y),
            diameter: 0.6,
            net,
            castellated: None,
            geometry: None,
        };
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 3,
            component: 1,
            position: Point::new(20.0, 10.0),
            rotation: 90.0,
            locked: None,
            side: None,
            pads: vec![pad("1", -1.0, 0.0, None), pad("2", 1.0, 0.0, Some(9))],
            preserved: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 4,
            component: 2,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pad("1", 0.0, 0.0, Some(5)), pad("2", 2.0, 0.0, Some(9))],
            preserved: Default::default(),
        });
        let text = ipc356_netlist(&project)?;
        let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('*')).collect();
        assert_eq!(lines.len(), 4, "one line per pad");
        assert!(
            lines[0].starts_with("00000R2"),
            "unconnected pads sort first"
        );
        assert!(
            lines[1].starts_with("00001R1"),
            "nets number in project order"
        );
        assert!(lines[2].starts_with("00002R1"));
        assert!(
            lines[3].starts_with("00002R2"),
            "same net sorts by reference"
        );
        for line in &lines {
            assert_eq!(line.chars().count(), 49, "fixed 49-column records");
        }
        assert!(
            lines[0].ends_with("0002000000009000"),
            "pad coordinates follow the rotated footprint"
        );
        assert!(lines[1].ends_with("0001000000010000"));
        Ok(())
    }

    #[test]
    fn testpoints_csv_lists_test_point_pads_with_side_and_units_in_the_header() -> Result<(), String>
    {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 7,
            name: "VBAT".into(),
            ..Default::default()
        });
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "TP1".into(),
            value: "VBAT".into(),
            kind: "library".into(),
            position: Point::new(4.0, 44.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: "TP".into(),
                offset: Point::default(),
                net: Some(7),
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: Some(pcbcraft_doc::LibrarySymbol {
                library: "project".into(),
                unit: 1,
                definition: pcbcraft_library::SymbolDefinition {
                    name: "TP_PAD".into(),
                    reference: "TP".into(),
                    value: "TP".into(),
                    description: "Test point".into(),
                    keywords: String::new(),
                    footprint: "Test_Pad".into(),
                    set: String::new(),
                    pins: vec![pcbcraft_library::SymbolPin {
                        number: "1".into(),
                        name: "TP".into(),
                        position: Point::new(0.0, 0.0),
                        angle: 0.0,
                        length: 2.54,
                        electrical_type: "passive".into(),
                        unit: 1,
                        body_style: 1,
                        graphical_style: "line".into(),
                        visible: true,
                    }],
                    graphics: vec![],
                    extends: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    retained: Default::default(),
                },
            }),
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "project".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "Test_Pad".into(),
                    pads: vec![pcbcraft_library::FootprintPad {
                        number: "1".into(),
                        pad_type: "smd".into(),
                        shape: "rect".into(),
                        position: Point::default(),
                        rotation: 0.0,
                        size: Point::new(1.0, 1.0),
                        layers: vec!["F.Cu".into()],
                        drill: None,
                        roundrect_ratio: None,
                        raw_source: String::new(),
                        chamfer: None,
                        polygon: Vec::new(),
                    }],
                    ..Default::default()
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        // The component rows must match the embedded symbol exactly.
        if let Some(c) = project.components.last_mut()
            && let Some(sym) = &c.library_symbol
        {
            c.pins = pcbcraft_doc::collapse_symbol_pins(&sym.definition)?;
            for pin in &mut c.pins {
                pin.net = Some(7);
            }
        }
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(4.0, 44.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.0,
                net: Some(7),
                castellated: None,
                geometry: Some(pcbcraft_library::FootprintPad {
                    number: "1".into(),
                    pad_type: "smd".into(),
                    shape: "rect".into(),
                    position: Point::default(),
                    rotation: 0.0,
                    size: Point::new(1.0, 1.0),
                    layers: vec!["F.Cu".into()],
                    drill: None,
                    roundrect_ratio: None,
                    raw_source: String::new(),
                    chamfer: None,
                    polygon: Vec::new(),
                }),
            }],
            preserved: Default::default(),
        });
        let text = testpoints_csv(&project)?;
        assert!(
            text.contains("# Coordinates and pad size in millimetres"),
            "header states units"
        );
        assert!(
            text.contains("# Side column: top or bottom"),
            "header states side vocabulary"
        );
        let data: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("NET,"))
            .collect();
        assert_eq!(data.len(), 1);
        assert_eq!(data[0], "VBAT,TP1,4.000,44.000,top,1.000");
        Ok(())
    }

    #[test]
    fn testpoints_csv_matches_the_showcase_test_pads() -> Result<(), String> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/showcase.pcbcraft");
        let project = load(&path)?;
        let text = testpoints_csv(&project)?;
        let data: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with('#') && !l.starts_with("NET,"))
            .collect();
        assert_eq!(data.len(), 2, "showcase carries two test points");
        assert!(
            data.iter().any(|r| r.starts_with("VBAT,TP1,")),
            "TP1 on VBAT"
        );
        assert!(data.iter().any(|r| r.starts_with("3V3,TP2,")), "TP2 on 3V3");
        Ok(())
    }

    #[test]
    fn drill_origin_shifts_drill_and_copper_coordinates_alike() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 7,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 9,
            net: 7,
            position: Point::new(30.0, 20.0),
            diameter: 0.7,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.drill_origin = Point::new(20.0, 10.0);
        project.validate()?;
        let files = gerber_files(&project)?;
        let drill = &files["pcb-Plated.drl"];
        assert!(
            drill.contains("X10.000Y10.000\n"),
            "drill coordinates are measured from the recorded origin"
        );
        assert!(
            !drill.contains("X30.000Y20.000"),
            "absolute coordinates are gone once an origin is recorded"
        );
        let copper = &files["pcb-F.Cu.gbr"];
        assert!(
            copper.contains("X10000000Y10000000") && !copper.contains("X30000000Y20000000"),
            "copper layers are measured from the same recorded origin"
        );
        project.board.drill_origin = Point::new(-5.0, 0.0);
        let files = gerber_files(&project)?;
        assert!(
            files["pcb-Plated.drl"].contains("X35.000Y20.000\n"),
            "a negative origin shifts the other way"
        );
        Ok(())
    }
    #[test]
    fn an_inch_project_shifts_copper_with_one_rounding() -> Result<(), String> {
        let smd = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 0.5),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        };
        let mut project = Project {
            unit: "inch".into(),
            ..Default::default()
        };
        project.board.drill_origin = Point::new(5.00005, 0.0);
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "C1".into(),
            value: "cap".into(),
            kind: "capacitor".into(),
            position: Point::new(10.0001, 0.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(0.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "C0402".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![smd.clone()],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(10.0001, 0.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 0.5,
                net: None,
                castellated: None,
                geometry: Some(smd),
            }],
            preserved: Default::default(),
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        let copper = &files["pcb-F.Cu.gbr"];
        // Single rounding: (10.0001 - 5.00005) / 25.4 = 0.19685236 in -> 196852 file units.
        // Double rounding (old path) gives 196853, which is wrong.
        assert!(
            copper.contains("X196852"),
            "copper coordinates use one rounding step, not two"
        );
        assert!(
            !copper.contains("X196853"),
            "double rounding (round then shift) must not appear"
        );
        Ok(())
    }
    #[test]
    fn a_traced_board_outline_replaces_the_rectangle_in_fabrication_output() -> Result<(), String> {
        let mut project = Project::default();
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(60.0, 0.0),
            Point::new(60.0, 40.0),
            Point::new(30.0, 40.0),
            Point::new(30.0, 20.0),
            Point::new(0.0, 20.0),
        ]);
        project.validate()?;
        let board = kicad_board(&project)?;
        assert!(
            board.contains("gr_poly") && !board.contains("gr_rect"),
            "the outline exports as one polygon, not a rectangle"
        );
        let files = gerber_files(&project)?;
        let outline = &files["pcb-Edge.gbr"];
        assert!(
            outline.contains("X30000000Y40000000D01*")
                && outline.contains("X30000000Y20000000D01*"),
            "the gerber edge layer traces every vertex"
        );
        let drawing = svg(&project, "pcb")?;
        assert!(
            drawing.contains("<polygon") && !drawing.contains("<rect width=\"60\""),
            "the preview draws the traced shape"
        );
        let dxf = dxf_board(&project)?;
        assert!(
            dxf.contains("30.0") && dxf.contains("40.0"),
            "the DXF edge polyline carries the outline vertices"
        );
        Ok(())
    }
    #[test]
    fn gerber_arc_policy_flattens_curved_tracks_when_arcs_are_off() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(15.0, 12.0)),
            preserved: Default::default(),
        });
        project.validate()?;
        let opts = GerberArcOptions {
            arcs: false,
            max_deviation: 0.01,
        };
        let (files, report) = gerber_files_with_options(&project, PACKAGE_CREATION_DATE, opts)?;
        let copper = &files["pcb-F.Cu.gbr"];
        assert!(
            !copper.contains("G02*") && !copper.contains("G03*"),
            "flattened copper uses straight draws only"
        );
        assert_eq!(report.arcs_written, 0);
        assert_eq!(report.arcs_flattened, 1);
        assert!(report.worst_deviation_mm <= 0.01);
        Ok(())
    }

    #[test]
    fn gerber_arc_policy_report_counts_written_arcs() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(15.0, 12.0)),
            preserved: Default::default(),
        });
        project.validate()?;
        let opts = GerberArcOptions::default_for(&project, &serde_json::Value::Null);
        let (files, report) = gerber_files_with_options(&project, PACKAGE_CREATION_DATE, opts)?;
        let copper = &files["pcb-F.Cu.gbr"];
        assert!(copper.contains("G75*") && copper.contains("G02*"));
        assert_eq!(report.arcs_written, 1);
        assert_eq!(report.arcs_flattened, 0);
        assert!(files["gerber-arc-report.txt"].contains("arcs written: 1"));
        Ok(())
    }

    #[test]
    fn a_newcomer_exports_a_curved_board_and_reads_a_report_of_arcs_written() -> Result<(), String>
    {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(15.0, 12.0)),
            preserved: Default::default(),
        });
        project.validate()?;
        let opts = GerberArcOptions::default_for(&project, &serde_json::Value::Null);
        let (files, report) = gerber_files_with_options(&project, PACKAGE_CREATION_DATE, opts)?;
        assert!(files["gerber-arc-report.txt"].contains("arcs written: 1"));
        assert_eq!(report.arcs_written, 1);
        Ok(())
    }

    #[test]
    fn curved_tracks_export_as_true_arcs_in_every_format() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "A".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(10.0, 10.0),
            end: Point::new(20.0, 10.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::Front,
            arc: Some(Point::new(15.0, 12.0)),
            preserved: Default::default(),
        });
        project.validate()?;
        let board = kicad_board(&project)?;
        assert!(
            board.contains("(arc (start 10 30) (mid 15 28) (end 20 30)"),
            "the board export keeps the curve as an arc, not a segment"
        );
        let files = gerber_files(&project)?;
        let copper = &files["pcb-F.Cu.gbr"];
        assert!(
            copper.contains("G02*") && copper.contains("J-5250000"),
            "the gerber draws a clockwise arc to the computed centre"
        );
        let drawing = svg(&project, "pcb")?;
        assert!(
            drawing.contains("A 7.250000 7.250000 0 0 1 20 10"),
            "the preview arc uses the true radius and flags"
        );
        let dxf = dxf_board(&project)?;
        assert!(
            dxf.contains("0\nARC") && dxf.contains("40\n7.250"),
            "the DXF drawing carries an ARC entity"
        );
        let arc = project.board.tracks[0].curve().ok_or("track has no arc")?;
        let ipc = ipc2581_text(&project)?;
        assert!(
            ipc.contains(&format!("centerX=\"{:.6}\"", arc.center.x))
                && ipc.contains(&format!("centerY=\"{:.6}\"", arc.center.y)),
            "the assembly exchange keeps the arc centre instead of flattening to a chord"
        );
        Ok(())
    }
    #[test]
    fn dxf_board_draws_tracks_vias_arcs_and_labels_as_entities() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 7,
            name: "SIG".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 10,
            net: 7,
            start: Point::new(10.0, 10.0),
            end: Point::new(30.0, 10.0),
            width: 0.3,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 11,
            net: 7,
            position: Point::new(30.0, 20.0),
            diameter: 0.7,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 12,
            layer: "board".into(),
            shape: "arc".into(),
            points: vec![
                Point::new(40.0, 10.0),
                Point::new(47.071, 17.071),
                Point::new(54.0, 10.0),
            ],
            width: 0.2,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 13,
            layer: "schematic".into(),
            shape: "line".into(),
            points: vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)],
            width: 0.2,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 14,
            text: "TOP".into(),
            position: Point::new(5.0, 5.0),
            size: 1.5,
            layer: pcbcraft_doc::Layer::Front,
            rotation: 90.0,
            component: None,
        });
        project.validate()?;
        let dxf = dxf_board(&project)?;
        assert!(
            dxf.starts_with("0\nSECTION\n2\nHEADER\n"),
            "a DXF file starts with a header section"
        );
        assert!(dxf.contains("$INSUNITS\n70\n4\n"), "millimetre units");
        assert!(
            dxf.ends_with("0\nENDSEC\n0\nEOF\n"),
            "a DXF file ends at EOF"
        );
        assert!(
            dxf.contains("0\nLWPOLYLINE\n8\nEdge\n90\n4\n70\n1\n"),
            "the board edge is a closed four-vertex polyline"
        );
        assert!(
            dxf.contains("0\nLINE\n8\nF_Cu\n10\n10.000\n20\n10.000\n11\n30.000\n21\n10.000\n"),
            "the front track becomes a line on the front copper layer"
        );
        assert!(
            dxf.contains("0\nCIRCLE\n8\nVia\n10\n30.000\n20\n20.000\n40\n0.350\n"),
            "the via pad becomes a circle"
        );
        assert!(
            dxf.contains("0\nCIRCLE\n8\nDrill\n10\n30.000\n20\n20.000\n40\n0.150\n"),
            "the via drill becomes its own circle"
        );
        assert!(
            dxf.contains("0\nARC\n8\nBoard_Graphics\n10\n47.000\n20\n10.071\n40\n7.000\n50\n359.419\n51\n180.581\n"),
            "a three-point board arc becomes a centre-radius arc"
        );
        assert!(
            !dxf.contains("0\nLINE\n8\nBoard_Graphics\n"),
            "schematic graphics stay out of the board drawing"
        );
        assert!(
            dxf.contains("0\nTEXT\n8\nF_Silk\n10\n5.000\n20\n5.000\n40\n1.500\n50\n90.0\n1\nTOP\n"),
            "board labels become rotated text entities"
        );
        assert!(
            !dxf.contains("\n0\nENTITY\n"),
            "entities carry their own type, not a placeholder"
        );
        assert_eq!(dxf_entities(&dxf)?.len(), 6, "six entities in all");
        Ok(())
    }
    #[test]
    fn dxf_entities_reads_back_the_shape_kinds_it_exports() -> Result<(), String> {
        let text = "0\nSECTION\n2\nENTITIES\n\
            0\nLINE\n8\nF_Cu\n10\n1.5\n20\n2.5\n11\n6.0\n21\n2.5\n\
            0\nCIRCLE\n8\nDrill\n10\n30\n20\n20\n40\n0.15\n\
            0\nARC\n8\nF_Cu\n10\n47\n20\n10\n40\n7\n50\n359\n51\n180\n\
            0\nLWPOLYLINE\n8\nEdge\n90\n4\n70\n1\n10\n0\n20\n0\n10\n60\n20\n0\n10\n60\n20\n40\n10\n0\n20\n40\n\
            0\nTEXT\n8\nF_Silk\n10\n5\n20\n5\n40\n1.5\n50\n90\n1\nR7\n\
            0\nSPLINE\n8\nX\n10\n1\n20\n1\n\
            0\nENDSEC\n0\nEOF\n";
        let entities = dxf_entities(text)?;
        assert_eq!(entities.len(), 5, "the unsupported spline is skipped");
        assert_eq!(
            entities[0],
            DxfEntity {
                layer: "F_Cu".into(),
                shape: DxfShape::Line {
                    start: Point::new(1.5, 2.5),
                    end: Point::new(6.0, 2.5),
                }
            }
        );
        assert!(matches!(
            entities[1].shape,
            DxfShape::Circle {
                center: Point { x: 30.0, y: 20.0 },
                radius: 0.15
            }
        ));
        assert!(matches!(
            entities[2].shape,
            DxfShape::Arc {
                radius: 7.0,
                start_deg: 359.0,
                ..
            }
        ));
        match &entities[3].shape {
            DxfShape::Polyline { points, closed } => {
                assert!(*closed, "the closed polyline reads back closed");
                assert_eq!(points.len(), 4);
                assert_eq!(points[3], Point::new(0.0, 40.0));
            }
            _ => return Err("a polyline should read back as a polyline".into()),
        }
        assert_eq!(
            entities[4],
            DxfEntity {
                layer: "F_Silk".into(),
                shape: DxfShape::Text {
                    at: Point::new(5.0, 5.0),
                    height: 1.5,
                    rotation: 90.0,
                    value: "R7".into(),
                }
            }
        );
        Ok(())
    }

    #[test]
    fn dxf_entities_reads_the_paired_export_format_with_layers() -> Result<(), String> {
        let mut project = Project::default();
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 1,
            layer: "board".into(),
            shape: "line".into(),
            points: vec![Point::new(1.0, 2.0), Point::new(9.0, 2.0)],
            width: 0.2,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        let text = dxf_board(&project)?;
        let entities = dxf_entities(&text)?;
        assert!(
            entities.iter().any(|e| e.layer == "Edge"
                && matches!(&e.shape, DxfShape::Polyline { closed: true, points } if points.len() == 4)),
            "the board outline reads back as a closed rectangle"
        );
        assert!(
            entities.iter().any(|e| e.layer == "Board_Graphics"
                && matches!(&e.shape, DxfShape::Polyline { points, closed: false }
                    if points == &vec![Point::new(1.0, 2.0), Point::new(9.0, 2.0)])),
            "the board graphic reads back on its layer"
        );
        Ok(())
    }

    #[test]
    fn dxf_entities_rejects_malformed_drawings() {
        let bad = [
            "0\nSECTION\n2\nENTITIES\n0\nLINE\n8\nX\n",
            "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n1\n20\n2\n",
            "0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n10\n1\n20\n2\n40\n0\n",
            "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n70\n1\n10\n1\n20\n1\n",
            "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\n1e999\n20\n2\n11\n3\n21\n4\n",
            "0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nnot-a-number\n20\n2\n11\n3\n21\n4\n",
        ];
        for text in bad {
            assert!(dxf_entities(text).is_err(), "{text} should be rejected");
        }
    }

    #[test]
    fn bom_csv_groups_identical_parts_and_quotes_tricky_cells() -> Result<(), String> {
        let mut project = Project::default();
        for (id, reference, value) in [
            (1, "R3", "10k"),
            (2, "R1", "10k"),
            (3, "R2", "10,000"),
            (4, "C1", "100n"),
        ] {
            project.components.push(pcbcraft_doc::Component {
                sourcing: Default::default(),
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: value.into(),
                kind: if value == "100n" {
                    "capacitor"
                } else {
                    "resistor"
                }
                .into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        appearances: vec![],
                        name: String::new(),
                        unit: 1,
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![pcbcraft_doc::ComponentField {
                    key: "Tolerance".into(),
                    value: if reference == "C1" {
                        "10%".into()
                    } else {
                        "".into()
                    },
                }],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        project.validate()?;
        let fields = ["Tolerance".to_string()];
        let text = bom_csv(&project, &fields, None)?;
        assert_eq!(
            text.lines().next(),
            Some("Reference,Value,Footprint,MPN,Manufacturer,Quantity,Tolerance"),
            "requested properties become extra columns"
        );
        assert_eq!(
            text.lines().nth(1),
            Some("R2,\"10,000\",starter pads,,,1,"),
            "rows sort by value, kind and footprint"
        );
        assert_eq!(
            text.lines().nth(2),
            Some("C1,100n,starter pads,,,1,10%"),
            "the property column follows the requested key"
        );
        assert_eq!(
            text.lines().nth(3),
            Some("\"R1, R3\",10k,starter pads,,,2,"),
            "identical parts collapse into one sorted reference list"
        );
        assert_eq!(
            bom_csv(&project, &[], None)?.lines().count(),
            4,
            "no extra columns, same three groups"
        );
        assert!(
            bom_csv(&project, &["".to_string()], None).is_err(),
            "empty key"
        );
        assert!(
            bom_csv(&project, &["x".repeat(65)], None).is_err(),
            "overlong key"
        );
        assert!(
            bom_csv(
                &project,
                &(1..=17).map(|i| format!("f{i}")).collect::<Vec<String>>(),
                None,
            )
            .is_err(),
            "too many properties"
        );
        Ok(())
    }

    #[test]
    fn bom_csv_reads_typed_sourcing_columns() -> Result<(), String> {
        let mut project = Project::default();
        let mut c = pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            id: 1,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(-1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
        };
        c.sourcing.manufacturer = "Yageo".into();
        c.sourcing.mpn = "RC0603".into();
        c.sourcing
            .set_supplier("Digi-Key", Some("311-ND"), None)
            .map_err(|e| e.to_string())?;
        project.components.push(c);
        project.validate()?;
        let text = bom_csv(
            &project,
            &[
                "MPN".to_string(),
                "Manufacturer".to_string(),
                "Suppliers".to_string(),
            ],
            None,
        )?;
        assert!(text.contains("RC0603"), "typed MPN in bom.csv: {text}");
        assert!(
            text.contains("Yageo"),
            "typed manufacturer in bom.csv: {text}"
        );
        assert!(
            text.contains("Digi-Key: 311-ND"),
            "supplier list in bom.csv: {text}"
        );
        Ok(())
    }

    #[test]
    fn bom_csv_prints_project_defined_columns_under_their_labels() -> Result<(), String> {
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
            id: 1,
            reference: "R1".into(),
            value: "10k".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    name: String::new(),
                    offset: Point::new(-1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    number: "1".into(),
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: vec![],
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            fields: vec![
                pcbcraft_doc::ComponentField {
                    key: "MPN".into(),
                    value: "RC0603-10K".into(),
                },
                pcbcraft_doc::ComponentField {
                    key: "Rating".into(),
                    value: "0.1W".into(),
                },
            ],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
        });
        project.bom_fields = vec![
            pcbcraft_doc::BomField {
                key: "MPN".into(),
                label: "Manufacturer part".into(),
            },
            pcbcraft_doc::BomField {
                key: "Rating".into(),
                label: String::new(),
            },
        ];
        project.validate()?;
        let text = bom_csv(&project, &[], None)?;
        assert!(
            text.starts_with("Reference,Value,Footprint,MPN,Manufacturer,Quantity,Rating\n"),
            "recorded columns print under their labels, falling back to the key"
        );
        assert!(
            text.contains("R1,10k,starter pads,RC0603-10K,,1,0.1W"),
            "recorded columns read the matching component properties"
        );
        let explicit = bom_csv(&project, &["MPN".to_string()], None)?;
        assert_eq!(
            explicit.lines().next(),
            Some("Reference,Value,Footprint,MPN,Manufacturer,Quantity"),
            "an explicit request overrides the recorded columns"
        );
        project.bom_fields.push(pcbcraft_doc::BomField {
            key: "MPN".into(),
            label: String::new(),
        });
        assert!(
            bom_csv(&project, &[], None).is_err(),
            "duplicate recorded keys are refused"
        );
        Ok(())
    }
    #[test]
    fn bom_csv_follows_a_variants_skips_and_footprint_swaps() -> Result<(), String> {
        let mut project = Project::default();
        for (id, reference) in [(1, "R1"), (2, "R2")] {
            project.components.push(pcbcraft_doc::Component {
                sourcing: Default::default(),
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: "10k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: [(-1.0, "1"), (1.0, "2")]
                    .map(|(x, number)| pcbcraft_doc::Pin {
                        number: number.into(),
                        name: String::new(),
                        offset: Point::new(x, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    })
                    .to_vec(),
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        project.variants.push(pcbcraft_doc::Variant {
            name: "Slim".into(),
            note: None,
            dnp: vec![2],
            omitted_parts: Default::default(),
            footprints: vec![pcbcraft_doc::FootprintOverride {
                component: 1,
                footprint: "R_0603".into(),
            }],
        });
        project.validate()?;
        let plain = bom_csv(&project, &[], None)?;
        assert!(
            plain.contains("starter pads") && plain.contains("R1, R2") && !plain.contains("R_0603"),
            "the plain bill lists both parts with the placed footprint"
        );
        let slim = bom_csv(&project, &[], Some("Slim"))?;
        assert!(
            slim.contains("R_0603") && !slim.contains("R2"),
            "the variant bill swaps the package and skips the unpopulated part"
        );
        assert!(
            bom_csv(&project, &[], Some("Ghost")).is_err(),
            "an unknown variant name is refused"
        );
        assert!(
            bom_csv(&project, &[], Some("")).is_ok(),
            "a blank variant name prints the plain bill"
        );
        assert!(
            bom_csv_with_dnp(&project, &[], None, BomDnp::List).is_err(),
            "the plain bill CSV refuses dnp: list"
        );
        Ok(())
    }

    #[test]
    fn parts_table_csv_lists_one_row_per_component() -> Result<(), String> {
        let mut project = Project::default();
        for (id, reference, value) in [(1, "R2", "10k"), (2, "R1", "1k")] {
            project.components.push(pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: value.into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: [(-1.0, "1"), (1.0, "2")]
                    .map(|(x, number)| pcbcraft_doc::Pin {
                        number: number.into(),
                        name: String::new(),
                        offset: Point::new(x, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    })
                    .to_vec(),
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            });
        }
        project.validate()?;
        let text = parts_table_csv(&project, &[], None, false)?;
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            vec![
                "reference,value,footprint",
                "R1,1k,starter pads",
                "R2,10k,starter pads",
            ]
        );
        Ok(())
    }

    #[test]
    fn parts_table_csv_layout_includes_side_rotation_and_lock() -> Result<(), String> {
        let back_pad = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: vec!["F.Cu".into()],
            drill: None,
            roundrect_ratio: None,
            chamfer: None,
            polygon: vec![],
            raw_source: String::new(),
        };
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "U1".into(),
            value: "MCU".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(-1.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Package".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "QFN-16".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![back_pad.clone()],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(5.0, 7.0),
            rotation: 90.0,
            locked: Some(true),
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 1.0,
                net: None,
                castellated: None,
                geometry: Some(back_pad),
            }],
            preserved: Default::default(),
            side: Some(pcbcraft_doc::Layer::Back),
        });
        project.validate()?;
        let text = parts_table_csv_layout(&project, None)?;
        assert!(
            text.contains("reference,value,package,side,rotation,locked,x_mm,y_mm"),
            "layout header lists placement columns"
        );
        assert!(
            text.contains("U1,MCU,QFN-16,back,90.000,true,5.000,7.000"),
            "layout row carries side, rotation, lock and position"
        );
        Ok(())
    }
    #[test]
    fn library_footprint_svg_shows_pads_holes_and_artwork() -> Result<(), String> {
        let definition = pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/DIP-8_W7.62mm.kicad_mod"
        ))
        .map_err(|e| e.to_string())?;
        let svg = footprint_svg(&definition)?;
        assert!(svg.starts_with("<?xml"), "the file is a real SVG document");
        assert!(svg.contains("<title>DIP-8_W7.62mm</title>"));
        let circles = svg.matches("<circle").count();
        assert!(
            (15..=16).contains(&circles),
            "eight pads plus eight holes, oval drills drawn as slots: {circles}"
        );
        assert!(
            svg.matches("<polygon").count() + svg.matches("<rect").count() >= 1,
            "rectangular artwork or pad outlines are drawn"
        );
        assert!(svg.contains("scale(1,-1)"), "the view is drawn y-up");
        assert!(
            svg.contains("width=\"") && svg.contains("mm\""),
            "sizes are in millimetres"
        );
        let empty = pcbcraft_library::FootprintDefinition {
            name: "BLANK".into(),
            description: String::new(),
            keywords: String::new(),
            pads: Vec::new(),
            graphics: Vec::new(),
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: Vec::new(),
            retained: Default::default(),
        };
        let svg = footprint_svg(&empty)?;
        assert!(svg.starts_with("<?xml"), "an empty footprint still renders");
        Ok(())
    }
    #[test]
    fn library_symbol_svg_shows_pins_and_body_artwork() -> Result<(), String> {
        let symbol = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/lm358.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .find(|s| s.name == "LM358")
        .ok_or("fixture symbol missing")?;
        let svg = symbol_svg(&symbol)?;
        assert!(svg.starts_with("<?xml"), "the file is a real SVG document");
        assert!(svg.contains("<title>LM358</title>"));
        assert!(symbol.pins.len() >= 8, "the fixture carries a full package");
        assert!(
            svg.matches("<line").count() >= symbol.pins.len(),
            "every pin of every unit is drawn as a line"
        );
        assert!(svg.contains(">8<"), "pin numbers are labelled");
        assert!(
            svg.contains("<rect") || svg.contains("<polyline"),
            "the body is drawn"
        );
        assert_eq!(
            svg.matches("<svg").count(),
            1,
            "exactly one root element is opened"
        );
        Ok(())
    }
    #[test]
    fn read_fp_assignments_skips_comments_and_rejects_bad_rows() -> Result<(), String> {
        let rows = read_fp_assignments("# header\n\nR1 /lib/R.kicad_mod\nR2\t/lib/D.kicad_mod\n")?;
        assert_eq!(
            rows,
            vec![
                ("R1".to_string(), "/lib/R.kicad_mod".to_string()),
                ("R2".to_string(), "/lib/D.kicad_mod".to_string())
            ]
        );
        assert!(
            read_fp_assignments("# only comments\n").is_err(),
            "a file with no rows is refused"
        );
        assert!(
            read_fp_assignments("R1").is_err(),
            "a row without a footprint path is refused"
        );
        assert!(
            read_fp_assignments("R*1 /lib/R.kicad_mod").is_err(),
            "a wildcard reference is refused"
        );
        let many = "R1 /lib/R.kicad_mod\n".repeat(65);
        assert!(
            read_fp_assignments(&many).is_err(),
            "the row count stays bounded"
        );
        Ok(())
    }
    #[test]
    fn netlist_text_lists_every_net_with_sorted_component_pins() -> Result<(), String> {
        let mut project = Project::default();
        for (id, name) in [(7, "UNUSED"), (8, "SIG"), (9, "GND")] {
            project.nets.push(pcbcraft_doc::Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        for (id, reference, p1, p2) in [(1, "R2", 9u64, 8), (2, "R1", 9, 9)] {
            project.components.push(pcbcraft_doc::Component {
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(p1),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: if reference == "R1" { None } else { Some(p2) },
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sheet: Default::default(),
                sourcing: Default::default(),
            });
        }
        project.validate()?;
        let text = netlist_text(&project)?;
        assert!(
            text.starts_with("# PCBCraft netlist\n"),
            "a parseable header"
        );
        assert!(
            text.contains("# nets: 2\n"),
            "nets without pins are not listed"
        );
        assert!(
            text.contains("GND R1.1 R2.1\n"),
            "pins sort by reference within the net"
        );
        assert!(text.contains("SIG R2.2\n"), "each net gets its own line");
        assert!(!text.contains("R1.2"), "a pin with no net is left out");
        Ok(())
    }
    #[test]
    fn gencad_text_records_components_pins_and_nets_in_mils() -> Result<(), String> {
        let project = real_library_project()?;
        let text = gencad_text(&project)?;
        let lines: Vec<&str> = text.lines().collect();
        assert!(
            !lines.iter().any(|l| l.starts_with("%N")),
            "a board without connected nets simply omits net records"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("%C\t")),
            "components are listed"
        );
        assert!(
            lines.iter().any(|l| l.starts_with("%P\t")),
            "pins are listed"
        );
        for line in &lines {
            let fields: Vec<&str> = line.split('\t').collect();
            match fields[0] {
                "%C" => {
                    assert_eq!(fields.len(), 10, "component records are fixed width");
                    assert!(!fields[1].is_empty(), "the reference is named");
                    for f in &fields[3..6] {
                        assert!(f.parse::<i64>().is_ok(), "positions are whole mils");
                    }
                }
                "%P" => {
                    assert_eq!(fields.len(), 11, "pin records are fixed width");
                    let component: usize =
                        fields[1].parse().map_err(|_| "pin indexes a component")?;
                    let placed = lines.iter().filter(|l| l.starts_with("%C")).count();
                    assert!(
                        component >= 1 && component <= placed,
                        "pin component indexes name listed components"
                    );
                    assert!(
                        ["round", "rect", "oval"].contains(&fields[6]),
                        "pin shapes are limited"
                    );
                    for f in [&fields[3], &fields[4], &fields[8], &fields[9]] {
                        assert!(
                            f.parse::<i64>().is_ok(),
                            "pin numbers are whole mils or flags"
                        );
                    }
                }
                "%N" => {
                    assert!(fields.len() >= 4, "net records name at least one member");
                    let count: usize = fields[2].parse().map_err(|_| "net counts its members")?;
                    assert_eq!(
                        fields.len() - 3,
                        count * 2,
                        "the member list matches the count"
                    );
                    for f in &fields[3..] {
                        let index: usize = f.parse().map_err(|_| "members are indexes")?;
                        assert!(index >= 1, "indexes start at one");
                    }
                }
                other => return Err(format!("unexpected record {other}")),
            }
        }
        Ok(())
    }

    #[test]
    fn gencad_text_lists_net_members_by_component_and_pad_index() -> Result<(), String> {
        let mut project = Project::default();
        let geometry = |number: &str, x: f64, back: bool| pcbcraft_library::FootprintPad {
            number: number.into(),
            pad_type: if back { "thru_hole" } else { "smd" }.into(),
            shape: "rect".into(),
            position: Point::new(x, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 1.0),
            layers: if back {
                vec![
                    "F.Cu".into(),
                    "B.Cu".into(),
                    "F.Mask".into(),
                    "B.Mask".into(),
                ]
            } else {
                vec!["F.Cu".into(), "F.Mask".into()]
            },
            drill: back.then(|| pcbcraft_library::Drill {
                size: Point::new(0.5, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let component =
            |id: u64, reference: &str, definition: &str, back: bool| pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(50),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Test".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: definition.into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![geometry("1", -1.0, back), geometry("2", 1.0, back)],
                        graphics: vec![],
                        model: None,
                        rules: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        source: None,
                        retained: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            };
        let footprint = |id: u64, component: u64, x: f64, y: f64, rotation: f64, back: bool| {
            pcbcraft_doc::Footprint {
                id,
                component,
                position: Point::new(x, y),
                rotation,
                locked: None,
                pads: vec![
                    pcbcraft_doc::Pad {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        diameter: 1.0,
                        net: Some(50),
                        castellated: None,
                        geometry: Some(geometry("1", -1.0, back)),
                    },
                    pcbcraft_doc::Pad {
                        number: "2".into(),
                        offset: Point::new(1.0, 0.0),
                        diameter: 1.0,
                        net: None,
                        castellated: None,
                        geometry: Some(geometry("2", 1.0, back)),
                    },
                ],
                preserved: Default::default(),
                side: Default::default(),
            }
        };
        project.nets.push(pcbcraft_doc::Net {
            id: 50,
            name: "PWR".into(),
            private: false,
            target_length: None,
            length_tolerance: None,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
        });
        project.components.push(component(1, "R5", "R0603", false));
        project.components.push(component(2, "U1", "SOIC-2", true));
        project
            .board
            .footprints
            .push(footprint(10, 1, 12.0, 8.0, 0.0, false));
        project
            .board
            .footprints
            .push(footprint(11, 2, 20.0, 15.0, 0.0, true));
        project.validate()?;
        let text = gencad_text(&project)?;
        let net_line = text
            .lines()
            .find(|l| l.starts_with("%N\t"))
            .ok_or("the named net is missing")?;
        assert_eq!(
            net_line, "%N\tPWR\t2\t1\t1\t2\t1",
            "the net names both footprints' first pad by component and pad index"
        );
        let pin_lines: Vec<&str> = text.lines().filter(|l| l.starts_with("%P\t")).collect();
        assert_eq!(pin_lines.len(), 4, "one record per placed pad");
        assert!(
            pin_lines[0].starts_with("%P\t1\t1\t1\t"),
            "pin records name their component, pad number and index"
        );
        assert_eq!(
            gencad_text(&Project::default()).err(),
            Some("board has no placed footprints to export".into()),
            "an empty board is rejected"
        );
        Ok(())
    }

    #[test]
    fn plot_csv_counts_each_copper_layer_and_totals() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 5,
            name: "GND".into(),
            ..Default::default()
        });
        let geometry = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "circle".into(),
            position: Point::new(2.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.7, 1.7),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(0.9, 0.9),
                offset: Point::new(0.0, 0.0),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        let geometry_two = pcbcraft_library::FootprintPad {
            number: "2".into(),
            position: Point::new(-2.0, 0.0),
            ..geometry.clone()
        };
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "R1".into(),
            value: "1k".into(),
            kind: "resistor".into(),
            position: Point::new(10.0, 20.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(8.0, 20.0),
                    net: Some(5),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(12.0, 20.0),
                    net: Some(5),
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "TEST-TH".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![geometry.clone(), geometry_two.clone()],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 11,
            component: 1,
            position: Point::new(10.0, 20.0),
            rotation: 90.0,
            locked: None,
            pads: vec![
                pcbcraft_doc::Pad {
                    number: "1".into(),
                    offset: Point::new(2.0, 0.0),
                    diameter: 1.7,
                    net: Some(5),
                    castellated: None,
                    geometry: Some(geometry),
                },
                pcbcraft_doc::Pad {
                    number: "2".into(),
                    offset: Point::new(-2.0, 0.0),
                    diameter: 1.7,
                    net: Some(5),
                    castellated: None,
                    geometry: Some(geometry_two),
                },
            ],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 21,
            net: 5,
            start: Point::new(1.0, 2.0),
            end: Point::new(8.0, 2.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Back,
            arc: None,
            preserved: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 31,
            net: 5,
            position: Point::new(4.0, 5.0),
            diameter: 0.8,
            drill: 0.4,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 41,
            position: Point::new(0.5, 0.5),
            diameter: 3.0,
            end: Default::default(),
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.board.texts.push(pcbcraft_doc::BoardText {
            id: 51,
            text: "TOP".into(),
            position: Point::new(9.0, 9.0),
            size: 1.0,
            layer: pcbcraft_doc::Layer::Front,
            rotation: 0.0,
            component: None,
        });
        project.validate().map_err(|e| format!("validate: {e}"))?;
        let text = plot_csv(&project)?;
        let rows: Vec<Vec<&str>> = text
            .trim_end()
            .lines()
            .map(|line| line.split(',').collect())
            .collect();
        assert_eq!(
            rows[0],
            vec![
                "layer",
                "pads",
                "tracks",
                "vias",
                "zones",
                "text",
                "fiducials",
                "holes",
                "min_x",
                "min_y",
                "max_x",
                "max_y"
            ]
        );
        // the through-hole pad, via and hole land on both copper layers;
        // the track is back-only and the text is front-only
        assert_eq!(rows[1][0], "B.Cu");
        assert_eq!(rows[2][0], "F.Cu");
        for row in &rows[1..3] {
            assert_eq!(row[1], "2", "{name}: two through-hole pads", name = row[0]);
            assert_eq!(row[3], "1", "{name}: one via", name = row[0]);
            assert_eq!(row[7], "1", "{name}: one hole", name = row[0]);
        }
        assert_eq!(rows[1][2], "1", "the back-only track is on the back row");
        assert_eq!(
            rows[2][2], "0",
            "the back-only track is not on the front row"
        );
        assert_eq!(rows[1][5], "0");
        assert_eq!(rows[2][5], "1", "the front-only text is on the front row");
        // the pad sits at (10, 22): offset (2, 0) rotated 90 degrees about (10, 20)
        assert_eq!(
            rows[2][8], "0.500",
            "the hole at (0.5, 0.5) sets the minimum"
        );
        assert_eq!(rows[2][11], "22.000", "the rotated pad sets the maximum y");
        assert_eq!(rows[3][0], "total");
        assert_eq!(rows[3][1], "4", "two pads counted on both layers each");
        assert_eq!(rows[3][2], "1");
        assert_eq!(rows[3][3], "2");
        assert_eq!(rows[3][5], "1");
        assert_eq!(rows[3][7], "2");
        let empty = plot_csv(&Project::default())?;
        assert!(
            empty
                .lines()
                .nth(1)
                .ok_or_else(|| "missing back layer row".to_string())?
                .contains(",0,0,0,0,0,0,0,"),
            "an empty board plots nothing on either layer"
        );
        Ok(())
    }

    #[test]
    fn hyperlynx_csv_lists_nets_with_comma_separated_component_pins() -> Result<(), String> {
        let mut project = Project::default();
        for (id, name) in [(7, "UNUSED"), (8, "SIG"), (9, "GND")] {
            project.nets.push(pcbcraft_doc::Net {
                id,
                name: name.into(),
                ..Default::default()
            });
        }
        for (id, reference, p1, p2) in [(1, "R2", 9u64, 8), (2, "R1", 9, 9)] {
            project.components.push(pcbcraft_doc::Component {
                sheet: 0,
                id,
                reference: reference.into(),
                value: "1k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        name: String::new(),
                        offset: Point::new(-1.0, 0.0),
                        net: Some(p1),
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: if reference == "R1" { None } else { Some(p2) },
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: Default::default(),
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sourcing: Default::default(),
            });
        }
        project.validate()?;
        let text = hyperlynx_csv(&project)?;
        assert_eq!(
            text, "GND,R1.1,R2.1\nSIG,R2.2\n",
            "nets sort by name, pins by reference, comma separated"
        );
        assert!(
            hyperlynx_csv(&Project::default()).err()
                == Some("design has no connected nets to export".into()),
            "an unconnected design is rejected rather than writing an empty file"
        );
        Ok(())
    }

    #[test]
    fn vias_render_pad_and_drill_in_the_pcb_preview() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            length_tolerance: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            target_length: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 2,
            net: 1,
            position: Point::new(30.0, 20.0),
            diameter: 1.4,
            drill: 0.8,
            backdrill: Default::default(),
            covering: Default::default(),
            covering_bottom: Default::default(),
            from_layer: Default::default(),
            preserved: Default::default(),
            to_layer: Default::default(),
        });
        project.validate()?;
        let pcb = svg(&project, "pcb")?;
        assert!(
            pcb.contains("<circle cx=\"30\" cy=\"20\" r=\"0.7\""),
            "the via pad must render at half its diameter"
        );
        assert!(
            pcb.contains("<circle cx=\"30\" cy=\"20\" r=\"0.4\" fill=\"#131c29\""),
            "the drilled hole must render as board interior"
        );
        Ok(())
    }
    #[test]
    fn labels_and_no_connect_flags_render_in_the_schematic_preview() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "VCC".into(),
            private: false,
            current: Default::default(),
            impedance_target: Default::default(),
            impedance_tolerance_pct: Default::default(),
            instance: Default::default(),
            insulation: Default::default(),
            length_tolerance: Default::default(),
            line_structure: Default::default(),
            max_length: Default::default(),
            reference_layers: Default::default(),
            return_path_rule: Default::default(),
            target_length: Default::default(),
            temperature_rise: Default::default(),
            working_voltage: Default::default(),
        });
        project.components.push(pcbcraft_doc::Component {
            id: 3,
            reference: "R9".into(),
            value: "1 k".into(),
            kind: "resistor".into(),
            position: Point::new(50.0, 30.0),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(-1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: Some(180.0),
                    unit: 1,
                    appearances: Default::default(),
                },
                pcbcraft_doc::Pin {
                    number: "2".into(),
                    name: String::new(),
                    offset: Point::new(1.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: Some(0.0),
                    unit: 1,
                    appearances: Default::default(),
                },
            ],
            units: vec![],
            library_symbol: None,
            library_footprint: None,
            compliance: Default::default(),
            fields: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sheet: Default::default(),
            sourcing: Default::default(),
        });
        project.drawn_wires.push(pcbcraft_doc::DrawnWire {
            id: 2,
            net: Some(1),
            points: vec![Point::new(10.0, 5.0), Point::new(20.0, 5.0)],
        });
        project.labels.push(pcbcraft_doc::Label {
            id: 4,
            kind: "global".into(),
            net: 1,
            position: Point::new(10.0, 5.0),
            rotation: 0.0,
            text: Default::default(),
            style: String::new(),
        });
        project.labels.push(pcbcraft_doc::Label {
            id: 5,
            kind: "junction".into(),
            net: 1,
            position: Point::new(20.0, 5.0),
            rotation: 0.0,
            text: Default::default(),
            style: String::new(),
        });
        project.no_connects.push(pcbcraft_doc::NoConnectFlag {
            id: 6,
            pin: pcbcraft_doc::PinRef {
                component: 3,
                pin: "2".into(),
                unit: None,
            },
        });
        project.validate()?;
        let schematic = svg(&project, "schematic")?;
        assert!(
            schematic.contains(">{VCC}</text>"),
            "a global label must render its braced net name"
        );
        assert!(
            schematic.contains("<circle cx=\"20\" cy=\"5\" r=\"0.35\""),
            "a junction must render as a dot on its wire vertex"
        );
        assert!(
            schematic.contains("stroke=\"#f58d79\""),
            "a no-connect flag must render its cross at the pin"
        );
        Ok(())
    }
    #[test]
    fn schematic_preview_png_draws_text_strokes_near_anchor() -> Result<(), String> {
        const BACKGROUND: [u8; 3] = [19, 28, 41];
        let mut project = Project::default();
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 1,
            layer: "schematic".into(),
            shape: "text".into(),
            points: vec![Point::new(50.0, 50.0)],
            width: 2.5,
            text: "A".into(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.validate()?;
        let png = preview_png(&project, "schematic")?;
        let image = image::load_from_memory(&png)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        let (mut min, mut max) = preview_bounds(&project, "schematic");
        min = min.offset(Point::new(-4.0, -4.0));
        max = max.offset(Point::new(4.0, 4.0));
        let scale = (880.0 / (max.x - min.x).max(1.0)).min(560.0 / (max.y - min.y).max(1.0));
        let anchor = project.graphics[0].points[0];
        let strokes = silk_font::text_strokes("A", anchor, 2.5, 0.0);
        let mid = strokes
            .first()
            .map(|(a, b)| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
            .ok_or("the letter A should stroke once")?;
        let px = (60.0 + (mid.x - min.x) * scale).round() as u32;
        let py = (60.0 + (mid.y - min.y) * scale).round() as u32;
        let pixel = image.get_pixel(px.min(999), py.min(679)).0;
        assert_ne!(
            pixel, BACKGROUND,
            "text strokes change pixels near the anchor in the schematic PNG preview"
        );
        Ok(())
    }

    #[test]
    fn graphics_render_outlines_and_text_in_previews() -> Result<(), String> {
        let mut project = Project::default();
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 1,
            layer: "schematic".into(),
            shape: "rect".into(),
            points: vec![Point::new(10.0, 10.0), Point::new(20.0, 15.0)],
            width: 0.2,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 2,
            layer: "schematic".into(),
            shape: "text".into(),
            points: vec![Point::new(12.0, 12.0)],
            width: 1.5,
            text: "REV B".into(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.graphics.push(pcbcraft_doc::Graphic {
            id: 3,
            layer: "board".into(),
            shape: "circle".into(),
            points: vec![Point::new(30.0, 20.0)],
            width: 4.0,
            text: String::new(),
            rotation: 0.0,
            sublayer: String::new(),
            color: Default::default(),
        });
        project.validate()?;
        let schematic = svg(&project, "schematic")?;
        assert!(
            schematic.contains("points=\"10,10 20,10 20,15 10,15 10,10\""),
            "rect graphic must render as a closed outline"
        );
        assert!(
            schematic.contains(">REV B</text>"),
            "text graphic must render its content"
        );
        assert!(
            !schematic.contains("30,20"),
            "board graphics must not leak into the schematic preview"
        );
        let pcb = svg(&project, "pcb")?;
        let circle = pcb
            .match_indices("<polyline points=\"34")
            .next()
            .map(|(i, _)| i)
            .ok_or("circle graphic missing from the pcb preview")?;
        assert!(
            pcb[circle..].contains("30,24"),
            "circle must pass through its topmost point"
        );
        Ok(())
    }
    #[test]
    fn previews_use_actual_symbol_and_non_circular_copper() -> Result<(), String> {
        let project = real_library_project()?;
        let schematic = svg(&project, "schematic")?;
        assert!(!schematic.contains("width=\"6\" height=\"3\""));
        assert!(schematic.contains("<polyline"));
        let pcb = svg(&project, "pcb")?;
        assert!(pcb.contains("#75928b"));
        assert!(pcb.contains("#e6c27d"));
        assert!(!pcb.contains("${REFERENCE}"));
        assert!(pcb.contains(">R1</text>"));
        let image = image::load_from_memory(&preview_png(&project, "pcb")?)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        let scale = (880.0 / project.board.width).min(560.0 / project.board.height);
        let pad = &project.board.footprints[0].pads[0];
        let x = (60.0 + (10.0 + pad.offset.x) * scale).round() as u32;
        let y = (60.0 + (10.0 + 0.6) * scale).floor() as u32;
        // At y=0.6 mm the real 1.4-mm-tall pad still has copper; a generic
        // 1.025-mm-diameter circular replacement would miss this location.
        assert_eq!(image.get_pixel(x, y).0, [230, 194, 125]);
        assert!(!preview_png(&project, "schematic")?.is_empty());
        Ok(())
    }
    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    #[ignore = "requires installed kicad-cli"]
    fn kicad_cli_reads_rotated_real_library_export() -> Result<(), String> {
        for mut project in [real_library_project()?, real_dip_project()?] {
            project.board.footprints[0].rotation = 90.0;
            let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
            let board = directory.path().join("library-board.kicad_pcb");
            std::fs::write(&board, kicad_board(&project)?).map_err(|e| e.to_string())?;
            let output = std::process::Command::new("kicad-cli")
                .args([
                    "pcb",
                    "export",
                    "svg",
                    "--mode-single",
                    "--layers",
                    "F.Cu,F.SilkS,F.Fab,F.CrtYd",
                    "--output",
                ])
                .arg(directory.path().join("library-board.svg"))
                .arg(&board)
                .output()
                .map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err(format!(
                    "KiCad rejected export: {} {}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            assert!(
                std::fs::read_dir(directory.path())
                    .map_err(|e| e.to_string())?
                    .filter_map(Result::ok)
                    .any(|entry| entry.path().extension().and_then(|s| s.to_str()) == Some("svg"))
            );
            let output = std::process::Command::new("kicad-cli")
                .args(["pcb", "export", "drill", "--format", "excellon", "--output"])
                .arg(directory.path())
                .arg(&board)
                .output()
                .map_err(|e| e.to_string())?;
            if !output.status.success() {
                return Err(format!(
                    "KiCad rejected drill export: {}",
                    String::from_utf8_lossy(&output.stderr)
                ));
            }
            if project.board.footprints[0].pads.iter().any(|p| {
                p.geometry
                    .as_ref()
                    .is_some_and(|g| g.pad_type == "thru_hole")
            }) {
                let mut positions = 0;
                for entry in std::fs::read_dir(directory.path()).map_err(|e| e.to_string())? {
                    let path = entry.map_err(|e| e.to_string())?.path();
                    if path.extension().and_then(|s| s.to_str()) == Some("drl") {
                        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                        positions += text
                            .lines()
                            .filter(|line| line.starts_with('X') && line.contains('Y'))
                            .count();
                    }
                }
                assert_eq!(
                    positions, 8,
                    "DIP8 must export all eight plated drill holes"
                );
            }
        }
        Ok(())
    }
    #[test]
    fn atomic_save_replaces_existing_project_and_load_validates() -> Result<(), String> {
        let directory = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = directory.path().join("design.pcbcraft");
        let mut p = Project::default();
        save(&p, &path)?;
        p.name = "Changed".into();
        save(&p, &path)?;
        assert_eq!(load(&path)?, p);
        atomic_write(&path, b"{\"format\":\"bad\"}")?;
        assert!(load(&path).is_err());
        Ok(())
    }
    #[test]
    fn document_roundtrip_and_unsupported_format() {
        let p = Project::default();
        let text = serde_json::to_string(&p);
        assert!(text.is_ok());
        if let Ok(text) = text {
            let loaded = serde_json::from_str::<Project>(&text);
            assert!(loaded.is_ok_and(|v| v == p));
        }
        let mut bad = p;
        bad.version = 999;
        assert!(bad.validate().is_err());
    }
    fn without_source_text(
        mut footprint: pcbcraft_library::FootprintDefinition,
    ) -> pcbcraft_library::FootprintDefinition {
        footprint.raw_source.clear();
        for pad in &mut footprint.pads {
            pad.raw_source.clear();
        }
        if let Some(model) = &mut footprint.model {
            model.raw_source.clear();
        }
        footprint
    }
    fn symbol_without_source_text(
        mut symbol: pcbcraft_library::SymbolDefinition,
    ) -> pcbcraft_library::SymbolDefinition {
        symbol.raw_source.clear();
        // A derived symbol is written with its inherited drawing folded in.
        symbol.extends = None;
        symbol
    }
    const FOOTPRINT_FIXTURES: [&str; 3] = [
        include_str!("../../library/tests/fixtures/R_0805_2012Metric.kicad_mod"),
        include_str!("../../library/tests/fixtures/DIP-8_W7.62mm.kicad_mod"),
        include_str!("../../library/tests/fixtures/unknown-nodes.kicad_mod"),
    ];
    const SYMBOL_FIXTURES: [&str; 4] = [
        include_str!("../../library/tests/fixtures/device.kicad_sym"),
        include_str!("../../library/tests/fixtures/lm358.kicad_sym"),
        include_str!("../../library/tests/fixtures/dual-common-supply.kicad_sym"),
        include_str!("../../library/tests/fixtures/unknown-nodes.kicad_sym"),
    ];
    #[test]
    fn footprint_library_text_round_trips_through_the_reader() -> Result<(), String> {
        for source in FOOTPRINT_FIXTURES {
            let footprint = pcbcraft_library::read_footprint(source).map_err(|e| e.to_string())?;
            let text = footprint_library_text(&footprint)?;
            let again = pcbcraft_library::read_footprint(&text).map_err(|e| e.to_string())?;
            assert_eq!(
                without_source_text(again),
                without_source_text(footprint.clone()),
                "{} changed across a write",
                footprint.name
            );
            let third = pcbcraft_library::read_footprint(&text).map_err(|e| e.to_string())?;
            assert_eq!(
                footprint_library_text(&third)?,
                text,
                "{} text is not stable across a second write",
                footprint.name
            );
        }
        Ok(())
    }
    #[test]
    fn symbol_library_text_round_trips_through_the_reader() -> Result<(), String> {
        for source in SYMBOL_FIXTURES {
            let symbols = pcbcraft_library::read_symbols(source).map_err(|e| e.to_string())?;
            assert!(!symbols.is_empty());
            for symbol in &symbols {
                let text = symbol_library_text(symbol)?;
                let again = pcbcraft_library::read_symbols(&text).map_err(|e| e.to_string())?;
                assert_eq!(again.len(), 1, "{} wrote stray symbols", symbol.name);
                let again = again.into_iter().next().ok_or("no symbol")?;
                assert_eq!(
                    symbol_without_source_text(again.clone()),
                    symbol_without_source_text(symbol.clone()),
                    "{} changed across a write",
                    symbol.name
                );
                assert_eq!(symbol_library_text(&again)?, text);
            }
        }
        Ok(())
    }
    #[test]
    fn library_fixtures_survive_lossless_write_round_trip() -> Result<(), String> {
        let footprint = pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/unknown-nodes.kicad_mod"
        ))
        .map_err(|e| e.to_string())?;
        assert_eq!(footprint.retained.len(), 2, "both unknown nodes are kept");
        let text = footprint_library_text(&footprint)?;
        for needle in [
            "(private_layers \"In1.Cu\" \"In2.Cu\")",
            "(net_tie_pad_groups \"1, 2\")",
            "(uuid \"11111111-1111-1111-1111-111111111111\")",
            "(thermal_bridge_angle 45)",
        ] {
            assert!(text.contains(needle), "footprint write lost {needle}");
        }
        let symbol = pcbcraft_library::read_symbols(include_str!(
            "../../library/tests/fixtures/unknown-nodes.kicad_sym"
        ))
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or("no symbol")?;
        assert_eq!(symbol.retained.len(), 1);
        assert!(symbol_library_text(&symbol)?.contains("(power_flag_hint yes)"));
        Ok(())
    }
    #[test]
    fn an_edited_pad_is_regenerated_instead_of_spliced() -> Result<(), String> {
        let mut footprint = pcbcraft_library::read_footprint(include_str!(
            "../../library/tests/fixtures/unknown-nodes.kicad_mod"
        ))
        .map_err(|e| e.to_string())?;
        footprint.pads[0].size.x = 1.5;
        let text = footprint_library_text(&footprint)?;
        assert!(
            !text.contains("11111111-1111"),
            "the stale source was written"
        );
        let again = pcbcraft_library::read_footprint(&text).map_err(|e| e.to_string())?;
        assert_eq!(again.pads[0].size.x, 1.5);
        Ok(())
    }

    #[test]
    fn symbol_library_text_round_trips_graphical_style_and_hide() -> Result<(), String> {
        let symbol = pcbcraft_library::SymbolDefinition {
            name: "DECO".into(),
            reference: "U".into(),
            value: "DECO".into(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: vec![pcbcraft_library::SymbolPin {
                number: "1".into(),
                name: "CLK".into(),
                position: Point::new(5.0, 0.0),
                angle: 180.0,
                length: 2.54,
                electrical_type: "input".into(),
                unit: 1,
                body_style: 1,
                graphical_style: "inverted_clock".into(),
                visible: false,
            }],
            graphics: vec![pcbcraft_library::UnitGraphic {
                unit: 1,
                body_style: 1,
                primitive: pcbcraft_library::Graphic::Rectangle {
                    start: Point::new(-2.0, -2.0),
                    end: Point::new(2.0, 2.0),
                    width: 0.12,
                    fill: "none".into(),
                    layer: "symbol".into(),
                },
            }],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: Default::default(),
        };
        symbol.validate().map_err(|e| e.to_string())?;
        let text = symbol_library_text(&symbol)?;
        assert!(text.contains("inverted_clock"));
        assert!(text.contains("(hide yes)"));
        let again = pcbcraft_library::read_symbols(&text).map_err(|e| e.to_string())?;
        assert_eq!(again.len(), 1);
        assert_eq!(again[0].pins, symbol.pins);
        Ok(())
    }

    #[test]
    fn symbol_svg_inverted_clock_pin_has_circle_at_connection() -> Result<(), String> {
        let symbol = pcbcraft_library::SymbolDefinition {
            name: "DECO".into(),
            reference: "U".into(),
            value: "DECO".into(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: vec![pcbcraft_library::SymbolPin {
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
            }],
            graphics: vec![],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: Default::default(),
        };
        let svg = symbol_svg(&symbol)?;
        assert!(
            svg.contains("<circle"),
            "inverted clock bubble renders as a circle"
        );
        Ok(())
    }

    #[test]
    fn schematic_preview_png_shows_clock_wedge_pixels() -> Result<(), String> {
        let definition = pcbcraft_library::SymbolPin {
            number: "1".into(),
            name: "CLK".into(),
            position: Point::new(-5.0, 0.0),
            angle: 0.0,
            length: 2.54,
            electrical_type: "input".into(),
            unit: 1,
            body_style: 1,
            graphical_style: "clock".into(),
            visible: true,
        };
        let symbol = pcbcraft_library::SymbolDefinition {
            name: "CLKPART".into(),
            reference: "U".into(),
            value: "CLKPART".into(),
            description: String::new(),
            keywords: String::new(),
            footprint: String::new(),
            set: String::new(),
            pins: vec![definition.clone()],
            graphics: vec![pcbcraft_library::UnitGraphic {
                unit: 1,
                body_style: 1,
                primitive: pcbcraft_library::Graphic::Rectangle {
                    start: Point::new(-3.0, -3.0),
                    end: Point::new(0.0, 3.0),
                    width: 0.12,
                    layer: "symbol".into(),
                    fill: Default::default(),
                },
            }],
            extends: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: Default::default(),
        };
        symbol.validate().map_err(|e| e.to_string())?;
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
            id: 1,
            reference: "U1".into(),
            value: "CLKPART".into(),
            kind: "library".into(),
            position: Point::new(40.0, 30.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: definition.number.clone(),
                name: definition.name.clone(),
                offset: definition.position,
                net: None,
                electrical_type: definition.electrical_type.clone(),
                direction: Some(definition.angle),
                unit: definition.unit,
                appearances: vec![],
            }],
            units: vec![],
            library_symbol: Some(pcbcraft_doc::LibrarySymbol {
                library: "project".into(),
                unit: 1,
                definition: symbol,
            }),
            library_footprint: None,
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
        });
        project.validate()?;
        let png = preview_png(&project, "schematic")?;
        let image = image::load_from_memory(&png)
            .map_err(|e| e.to_string())?
            .to_rgb8();
        let anchor = project.components[0].position.offset(definition.position);
        let (min, max) = preview_bounds(&project, "schematic");
        let scale =
            (880.0 / (max.x - min.x + 8.0).max(1.0)).min(560.0 / (max.y - min.y + 8.0).max(1.0));
        let px = (60.0 + (anchor.x - (min.x - 4.0)) * scale).round() as u32;
        let py = (60.0 + (anchor.y - (min.y - 4.0)) * scale).round() as u32;
        let pixel = image.get_pixel(px.min(999), py.min(679));
        assert!(
            pixel.0[0] > 40 || pixel.0[1] > 40,
            "connection area should carry pin ink, got {:?}",
            pixel.0
        );
        Ok(())
    }

    #[test]
    fn svg_entities_reads_shape_kinds_with_a_y_flip_and_unit_conversion() -> Result<(), String> {
        let drawing = "<svg width=\"2in\" height=\"5cm\">\
            <line x1=\"10mm\" y1=\"10mm\" x2=\"1pt\" y2=\"0mm\" stroke=\"#ff0000\"/>\
            <!-- a comment between shapes -->\
            <polyline points=\"1,2 3,4 5,6\"/>\
            <polygon points=\"1,2 3,4 5,6 7,8\" stroke=\"EDGE\"/>\
            <rect x=\"0mm\" y=\"40mm\" width=\"3mm\" height=\"2mm\"/>\
            <circle cx=\"5mm\" cy=\"45mm\" r=\"2mm\"/>\
            <text x=\"5mm\" y=\"45mm\" font-size=\"2mm\">A &amp; B</text>\
            <g><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/></g>\
            <ellipse cx=\"1\" cy=\"1\" rx=\"1\" ry=\"1\"/>\
            </svg>";
        let out = svg_entities(drawing)?;
        assert_eq!(
            out.len(),
            6,
            "grouped shapes and unknown shapes are skipped"
        );
        assert_eq!(out[0].layer, "#ff0000");
        match &out[0].shape {
            SvgShape::Line { start, end } => {
                assert!((start.x - 10.0).abs() < 1e-9, "mm suffix");
                assert!((start.y - 40.0).abs() < 1e-9, "50mm page flips y up");
                assert!((end.x - 25.4 / 72.0).abs() < 1e-9, "pt scale");
                assert!((end.y - 50.0).abs() < 1e-9);
            }
            other => Err(format!("expected a line, got {other:?}"))?,
        }
        match &out[1].shape {
            SvgShape::Polyline { points, closed } => {
                assert_eq!(points.len(), 3);
                assert!(!closed, "polylines stay open");
            }
            other => Err(format!("expected a polyline, got {other:?}"))?,
        }
        match &out[2].shape {
            SvgShape::Polyline { points, closed } => {
                assert_eq!(points.len(), 4);
                assert!(closed, "polygons close");
                assert_eq!(out[2].layer, "EDGE");
            }
            other => Err(format!("expected a polygon, got {other:?}"))?,
        }
        match &out[3].shape {
            SvgShape::Polyline { points, closed } => {
                assert!(closed);
                assert_eq!(points.len(), 4);
                assert!((points[0].y - 10.0).abs() < 1e-9, "y 40mm flips to 10mm");
                assert!((points[2].x - 3.0).abs() < 1e-9);
            }
            other => Err(format!("expected a rect outline, got {other:?}"))?,
        }
        match &out[4].shape {
            SvgShape::Circle { center, radius } => {
                assert!((center.y - 5.0).abs() < 1e-9);
                assert!((radius - 2.0).abs() < 1e-9);
            }
            other => Err(format!("expected a circle, got {other:?}"))?,
        }
        match &out[5].shape {
            SvgShape::Text { at, height, value } => {
                assert_eq!(value, "A & B", "the five predefined entities decode");
                assert!((height - 2.0).abs() < 1e-9);
                assert!((at.y - 5.0).abs() < 1e-9);
            }
            other => Err(format!("expected text, got {other:?}"))?,
        }
        Ok(())
    }

    #[test]
    fn sheet_file_reads_components_and_ports_with_defaults() -> Result<(), String> {
        let file = sheet_file(
            r#"{"name":"power","components":[
                {"kind":"resistor","reference":"R1","position":{"x":10,"y":20},
                 "fields":[{"key":"Datasheet","value":"x"}]},
                {"kind":"led","position":{"x":-5,"y":2.5},"rotation":90,"value":""}],
             "ports":[{"name":"VIN","position":{"x":0,"y":0},"net":"5V"},
                      {"name":"GND","position":{"x":1,"y":1}}]}"#,
        )?;
        assert_eq!(file.name.as_deref(), Some("power"));
        assert_eq!(file.components.len(), 2);
        assert_eq!(file.components[0].reference.as_deref(), Some("R1"));
        assert_eq!(
            file.components[0].fields,
            vec![("Datasheet".to_string(), "x".to_string())]
        );
        assert_eq!(file.components[1].rotation, 90.0);
        assert!(file.components[1].reference.is_none());
        assert_eq!(file.components[1].value.as_deref(), Some(""));
        assert_eq!(file.ports.len(), 2);
        assert_eq!(file.ports[0].net.as_deref(), Some("5V"));
        assert!(file.ports[1].net.is_none());
        Ok(())
    }

    #[test]
    fn sheet_file_refuses_malformed_pages() {
        let many = vec![r#"{"kind":"led","position":{"x":0,"y":0}}"#; 257].join(",");
        for text in [
            "not json",
            "[]",
            r#"{"components":[]}"#,
            r#"{"extra":1,"components":[{"kind":"led","position":{"x":0,"y":0}}]}"#,
            r#"{"components":[{"kind":"led","position":{"x":0,"y":0},"rot":0}]}"#,
            r#"{"components":[{"position":{"x":0,"y":0}}]}"#,
            r#"{"components":[{"kind":"led","position":{"x":0,"y":0},"rotation":"x"}]}"#,
            r#"{"components":[{"kind":"led","position":{"x":0,"y":0},"z":1}]}"#,
            r#"{"components":[{"kind":"led","position":{"x":0,"y":0},"fields":[
                {"key":"a","value":"x"},{"key":"a"}]}]}"#,
            r#"{"ports":[{"name":"VIN-1","position":{"x":0,"y":0}}]}"#,
            r#"{"ports":[{"name":"A","position":{"x":1e12,"y":0}}]}"#,
            r#"{"ports":[{"name":"A","position":{"x":0,"y":0},"extra":2}]}"#,
            &format!(r#"{{"components":[{many}]}}"#),
        ] {
            assert!(sheet_file(text).is_err(), "{text} should fail");
        }
    }

    #[test]
    fn svg_entities_runs_paths_and_falls_back_to_the_view_box_height() -> Result<(), String> {
        let drawing =
            "<svg viewBox=\"0 0 10 30\"><path d=\"M1 2h3l-3-4v-2zM 4 4 5,5 6,6M 8 8 9 9\"/></svg>";
        let out = svg_entities(drawing)?;
        assert_eq!(out.len(), 3, "each subpath becomes one polyline");
        match &out[0].shape {
            SvgShape::Polyline { points, closed } => {
                assert!(closed, "Z closes the subpath");
                assert_eq!(points.len(), 5);
                assert!(
                    (points[1].x - 4.0).abs() < 1e-9,
                    "h is relative and sign-flush"
                );
                assert!((points[2].x - 1.0).abs() < 1e-9 && (points[2].y - 32.0).abs() < 1e-9);
                assert!((points[3].y - 34.0).abs() < 1e-9, "v is relative");
                assert!(
                    (points[0].x - points[4].x).abs() < 1e-9
                        && (points[0].y - points[4].y).abs() < 1e-9,
                    "Z returns to the subpath start"
                );
            }
            other => Err(format!("expected a closed subpath, got {other:?}"))?,
        }
        match &out[1].shape {
            SvgShape::Polyline { points, closed } => {
                assert!(!closed);
                assert_eq!(points.len(), 3, "M keeps collecting implicit Ls");
                assert!((points[0].x - 4.0).abs() < 1e-9 && (points[2].x - 6.0).abs() < 1e-9);
            }
            other => Err(format!("expected an open subpath, got {other:?}"))?,
        }
        match &out[2].shape {
            SvgShape::Polyline { points, closed } => {
                assert_eq!(points.len(), 2, "the third M starts a new subpath");
                assert!(!closed);
                assert!(
                    (points[0].x - 8.0).abs() < 1e-9 && (points[0].y - 22.0).abs() < 1e-9,
                    "viewBox height 30 flips y"
                );
            }
            other => Err(format!("expected the last subpath, got {other:?}"))?,
        }
        Ok(())
    }

    #[test]
    fn svg_entities_rejects_malformed_drawings() {
        let bad = [
            "no markup at all",
            "<svg width=\"1mm\" height=\"0mm\"><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/></svg>",
            "<svg width=\"1mm\" height=\"1pc\"><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/></svg>",
            "<svg><path d=\"M0 0 C1 1 2 2 3 3\"/></svg>",
            "<svg><path d=\"M0 0 Q1 1 2 2\"/></svg>",
            "<svg><polyline points=\"1,2 3\"/></svg>",
            "<svg><polyline points=\"1,2 x,4\"/></svg>",
            "<svg><polygon points=\"1,2 3,4 5,6 7,8 9,10 11,12 13,14 15,16 17,18 19,20 21,22 23,24 25,26 27,28 29,30 31,32 33,34 35,36 37,38 39,40 41,42 43,44 45,46 47,48 49,50 51,52 53,54 55,56 57,58 59,60 61,62 63,64 65,66 67,68 69,70 71,72 73,74 75,76 77,78 79,80 81,82 83,84 85,86 87,88 89,90 91,92 93,94 95,96 97,98 99,100 101,102 103,104 105,106 107,108 109,110 111,112 113,114 115,116 117,118 119,120 121,122 123,124 125,126 127,128 129,130 131,132 133,134 135,136 137,138 139,140 141,142 143,144 145,146 147,148 149,150 151,152 153,154 155,156 157,158 159,160 161,162 163,164 165,166 167,168 169,170 171,172 173,174 175,176 177,178 179,180 181,182 183,184 185,186 187,188 189,190 191,192 193,194 195,196 197,198 199,200 201,202 203,204 205,206 207,208 209,210 211,212 213,214 215,216 217,218 219,220 221,222 223,224 225,226 227,228 229,230 231,232 233,234 235,236 237,238 239,240 241,242 243,244 245,246 247,248 249,250 251,252 253,254 255,256 257,258 259,260 261,262 263,264 265,266 267,268 269,270 271,272 273,274 275,276 277,278 279,280 281,282 283,284 285,286 287,288 289,290 291,292 293,294 295,296 297,298 299,300 301,302 303,304 305,306 307,308 309,310 311,312 313,314 315,316 317,318 319,320 321,322 323,324 325,326 327,328 329,330 331,332 333,334 335,336 337,338 339,340 341,342 343,344 345,346 347,348 349,350 351,352 353,354 355,356 357,358 359,360 361,362 363,364 365,366 367,368 369,370 371,372 373,374 375,376 377,378 379,380 381,382 383,384 385,386 387,388 389,390 391,392 393,394 395,396 397,398 399,400 401,402 403,404 405,406 407,408 409,410 411,412 413,414 415,416 417,418 419,420 421,422 423,424 425,426 427,428 429,430 431,432 433,434 435,436 437,438 439,440 441,442 443,444 445,446 447,448 449,450 451,452 453,454 455,456 457,458 459,460 461,462 463,464 465,466 467,468 469,470 471,472 473,474 475,476 477,478 479,480 481,482 483,484 485,486 487,488 489,490 491,492 493,494 495,496 497,498 499,500 501,502 503,504 505,506 507,508 509,510 511,512 513,514\"/></svg>",
            "<svg><circle cx=\"1\" cy=\"1\" r=\"0\"/></svg>",
            "<svg><circle cx=\"1\" cy=\"1\" r=\"1001mm\"/></svg>",
            "<svg><rect x=\"0\" y=\"0\" width=\"0\" height=\"2\"/></svg>",
            "<svg><text x=\"1\" y=\"1\">abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyz</text></svg>",
            "<svg><line x1=\"0\" y1=\"0\" x2=\"1\"/></svg>",
            "<svg><line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"",
            "<svg><!-- oops <line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/></svg>",
            "<svg><line x1=\"1e999\" y1=\"0\" x2=\"1\" y2=\"1\"/></svg>",
        ];
        for text in bad {
            let e = svg_entities(text);
            assert!(e.is_err(), "{text} should be rejected, got {e:?}");
        }
        let many = format!(
            "<svg>{}</svg>",
            "<line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/>".repeat(513)
        );
        assert!(svg_entities(&many).is_err(), "the entity cap is 512");
        let fits = format!(
            "<svg>{}</svg>",
            "<line x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"/>".repeat(512)
        );
        assert_eq!(svg_entities(&fits).map(|v| v.len()), Ok(512));
    }

    /// The 0805 fixture with pad 1 chamfered on its outer corners and pad 2 a
    /// concave custom polygon, plus a front track for the copper writer.
    fn shaped_pad_project() -> Result<Project, String> {
        let mut project = real_library_project()?;
        let c = &mut project.components[0];
        let source = c.library_footprint.as_mut().ok_or("no footprint")?;
        let first = source.definition.pads.get_mut(0).ok_or("no pad 1")?;
        first.shape = "chamfered".into();
        first.roundrect_ratio = None;
        first.chamfer = Some(pcbcraft_library::PadChamfer {
            ratio: 0.25,
            corners: pcbcraft_library::ChamferCorners {
                top_left: true,
                bottom_left: true,
                ..Default::default()
            },
        });
        let second = source.definition.pads.get_mut(1).ok_or("no pad 2")?;
        second.shape = "custom".into();
        second.roundrect_ratio = None;
        second.size = Point::new(0.5, 0.5);
        second.polygon = vec![
            Point::new(-0.5, -0.7),
            Point::new(0.5, -0.7),
            Point::new(0.5, 0.7),
            Point::new(0.0, 0.4),
            Point::new(-0.5, 0.7),
        ];
        let pads = source.definition.pads.clone();
        let placed = &mut project.board.footprints[0];
        for (pad, geometry) in placed.pads.iter_mut().zip(pads) {
            pad.diameter = geometry.size.x.min(geometry.size.y);
            pad.geometry = Some(geometry);
        }
        project.nets.push(pcbcraft_doc::Net {
            id: 7,
            name: "probe".into(),
            ..Default::default()
        });
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 8,
            net: 7,
            start: Point::new(5.0, 30.0),
            end: Point::new(15.0, 30.0),
            width: 0.25,
            layer: pcbcraft_doc::Layer::Front,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        Ok(project)
    }
    #[test]
    fn parameters_survive_save_and_open() -> Result<(), String> {
        let mut project = Project::default();
        project.parameters.insert(
            "hole_pitch".into(),
            pcbcraft_doc::Parameter {
                value: 3.2,
                note: "mounting holes".into(),
            },
        );
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 5,
            position: Point::new(3.2, 8.0),
            diameter: 1.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.bindings.push(pcbcraft_doc::Binding {
            object: 5,
            field: pcbcraft_doc::Field::HoleX,
            parameter: "hole_pitch".into(),
        });
        project.validate()?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("parameters.pcbcraft");
        save(&project, &path)?;
        let loaded = load(&path)?;
        assert_eq!(loaded, project);
        assert_eq!(loaded.parameters["hole_pitch"].value, 3.2);
        assert_eq!(loaded.parameters["hole_pitch"].note, "mounting holes");
        assert_eq!(loaded.bindings[0].field, pcbcraft_doc::Field::HoleX);
        Ok(())
    }
    #[test]
    fn projects_without_parameters_still_load() -> Result<(), String> {
        let project = Project::default();
        let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        assert!(!text.contains("\"parameters\""));
        assert!(!text.contains("\"bindings\""));
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("plain.pcbcraft");
        std::fs::write(&path, &text).map_err(|e| e.to_string())?;
        let loaded = load(&path)?;
        assert!(loaded.parameters.is_empty());
        assert!(loaded.bindings.is_empty());
        assert_eq!(loaded, project);
        Ok(())
    }
    #[test]
    fn companion_rules_survive_save_and_load() -> Result<(), String> {
        let mut project = Project::default();
        project.companion_rules.push(pcbcraft_doc::CompanionRule {
            id: "usb-series".into(),
            name: "USB series resistor".into(),
            net_patterns: vec!["USB_*".into()],
            required_kind: "resistor".into(),
            value_min: Some("22".into()),
            value_max: Some("33".into()),
            before_kind: None,
            anchor_kind: None,
            sink_kind: None,
            count: None,
            exactly: None,
            role: None,
            finding_code: Some("missing_series_resistor".into()),
        });
        project.validate()?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("companion.pcbcraft");
        save(&project, &path)?;
        let loaded = load(&path)?;
        assert_eq!(loaded.companion_rules, project.companion_rules);
        Ok(())
    }
    #[test]
    fn chamfered_and_custom_pads_survive_project_save_and_load() -> Result<(), String> {
        let project = shaped_pad_project()?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("shaped.pcbcraft");
        save(&project, &path)?;
        let loaded = load(&path)?;
        // A part saved with the legacy "library" kind loads with the kind its
        // symbol implies; nothing else changes.
        let mut expected = project.clone();
        expected.migrate_component_kinds();
        assert_eq!(loaded, expected);
        let pads = &loaded.board.footprints[0].pads;
        assert!(pads.iter().any(|p| {
            p.geometry
                .as_ref()
                .is_some_and(|g| g.chamfer.is_some_and(|c| c.ratio == 0.25))
        }));
        assert!(
            pads.iter()
                .any(|p| p.geometry.as_ref().is_some_and(|g| g.polygon.len() == 5))
        );
        Ok(())
    }
    #[test]
    fn chamfered_and_custom_pads_survive_kicad_export_and_reimport() -> Result<(), String> {
        let project = shaped_pad_project()?;
        let board = kicad_board(&project)?;
        assert!(board.contains("(chamfer_ratio 0.25) (chamfer top_left bottom_left)"));
        assert!(board.contains("(primitives (gr_poly (pts (xy -0.5 -0.7)"));
        let exported = pcbcraft_library::read_footprint(extract_footprint(&board)?)
            .map_err(|e| e.to_string())?;
        // A footprint embedded in a board also carries placement expressions
        // (uuid, at); only pad-level refusals matter here.
        assert!(
            exported.unsupported.iter().all(|u| !u.contains("pad")),
            "{:?}",
            exported.unsupported
        );
        let source = &project.components[0]
            .library_footprint
            .as_ref()
            .ok_or("no footprint")?
            .definition;
        for (back, original) in exported.pads.iter().zip(&source.pads) {
            assert_eq!(back.shape, original.shape);
            assert_eq!(back.chamfer, original.chamfer);
            assert_eq!(back.polygon, original.polygon);
            assert_eq!(back.size, original.size);
            assert_eq!(back.roundrect_ratio, original.roundrect_ratio);
        }
        Ok(())
    }
    /// Reads back the aperture macros and flashes of a writer-generated file and
    /// returns each flashed outline in board coordinates (y-down).
    fn gerber_outlines(text: &str) -> Result<Vec<Vec<Point>>, String> {
        let mut macros: BTreeMap<String, Vec<Point>> = BTreeMap::new();
        let mut apertures: BTreeMap<String, Vec<Point>> = BTreeMap::new();
        let mut current: Option<String> = None;
        let mut outlines = vec![];
        let mut lines = text.lines();
        while let Some(line) = lines.next() {
            if let Some(name) = line.strip_prefix("%AM").and_then(|l| l.strip_suffix('*')) {
                let primitive = lines.next().ok_or("macro without primitive")?;
                let numbers = primitive
                    .trim_end_matches("*%")
                    .split(',')
                    .map(|n| n.parse::<f64>().map_err(|e| e.to_string()))
                    .collect::<Result<Vec<_>, _>>()?;
                let (head, rest) = numbers.split_at(3);
                assert_eq!(head[..2], [4.0, 1.0], "outline primitive, exposure on");
                assert_eq!(rest.last(), Some(&0.0), "no macro rotation");
                let vertices: Vec<Point> = rest[..rest.len() - 1]
                    .chunks(2)
                    .map(|xy| Point::new(xy[0], xy[1]))
                    .collect();
                assert_eq!(vertices.len() as f64, head[2] + 1.0);
                assert_eq!(vertices.first(), vertices.last(), "outline is closed");
                macros.insert(name.to_owned(), vertices);
            } else if let Some(def) = line.strip_prefix("%ADD").and_then(|l| l.strip_suffix("*%")) {
                let split = def.find(|c: char| !c.is_ascii_digit()).ok_or("bad AD")?;
                let (code, template) = def.split_at(split);
                if let Some(vertices) = macros.get(template) {
                    apertures.insert(format!("D{code}"), vertices.clone());
                }
            } else if let Some(code) = line.strip_suffix('*').filter(|l| l.starts_with('D')) {
                current = Some(code.to_owned());
            } else if let Some(flash) = line.strip_suffix("D03*") {
                let (x, y) = flash
                    .strip_prefix('X')
                    .and_then(|l| l.split_once('Y'))
                    .ok_or("bad flash")?;
                let at = Point::new(
                    x.parse::<f64>().map_err(|e| e.to_string())? / 1e6,
                    y.parse::<f64>().map_err(|e| e.to_string())? / 1e6,
                );
                if let Some(vertices) = current.as_ref().and_then(|c| apertures.get(c)) {
                    outlines.push(
                        vertices
                            .iter()
                            .map(|v| Point::new(at.x + v.x, at.y + v.y))
                            .collect(),
                    );
                }
            }
        }
        Ok(outlines)
    }
    #[test]
    fn gerber_copper_flashes_chamfered_and_custom_pads_through_outline_macros() -> Result<(), String>
    {
        let mut project = shaped_pad_project()?;
        project.board.footprints[0].rotation = 30.0;
        let text = gerber_copper(&project, pcbcraft_doc::Layer::Front)?;
        let fixture = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/shaped_pads_F_Cu.gbr");
        if pcbcraft_testkit::blessing() {
            std::fs::write(&fixture, &text).map_err(|e| e.to_string())?;
        }
        let expected = std::fs::read_to_string(&fixture).map_err(|e| e.to_string())?;
        let strip_volatile = |s: &str| -> String {
            s.lines()
                .filter(|line| {
                    !line.starts_with("%TF.MD5,") && !line.starts_with("%TF.CreationDate,")
                })
                .collect::<Vec<_>>()
                .join("\n")
                + "\n"
        };
        assert_eq!(
            strip_volatile(&text),
            strip_volatile(&expected),
            "Gerber output drifted from the reviewed fixture"
        );
        assert!(text.contains("%FSLAX46Y46*%") && text.contains("%MOMM*%"));
        assert!(text.ends_with("M02*\n"));
        assert_eq!(
            text.matches("%AMPAD").count(),
            2,
            "one macro per shaped pad"
        );
        assert!(text.contains("%ADD10C,0.25*%"), "track aperture");
        // Oracle: macro vertices plus flash points must reproduce the outlines
        // the document gives for the rotated footprint, chamfer cuts included.
        let outlines = gerber_outlines(&text)?;
        let f = &project.board.footprints[0];
        assert_eq!(outlines.len(), 2);
        for (pad, outline) in f.pads.iter().zip(&outlines) {
            let expected: Vec<Point> = pad
                .outline_points()
                .into_iter()
                .map(|v| f.place(v))
                .collect();
            assert_eq!(expected.len(), outline.len());
            for (a, b) in expected.iter().zip(outline) {
                assert!(a.distance(*b) < 2e-6, "{a:?} vs {b:?}");
            }
        }
        assert_eq!(
            outlines[0].len(),
            7,
            "rectangle with two corners cut, closed"
        );
        assert_eq!(outlines[1].len(), 6, "five-vertex custom polygon, closed");
        // The back layer of an SMD-only board has the back track only (none here).
        let back = gerber_copper(&project, pcbcraft_doc::Layer::Back)?;
        assert!(!back.contains("D03*") && !back.contains("%AM"));
        assert!(back.contains("%TF.FileFunction,Copper,L2,Bot*%"));
        Ok(())
    }

    fn sample_board_with_two_by_two_panel() -> Result<pcbcraft_doc::Project, String> {
        let json = include_str!("../tests/fixtures/sample_led_panel_base.json");
        let mut p: pcbcraft_doc::Project = serde_json::from_str(json).map_err(|e| e.to_string())?;
        p.validate()?;
        p.panel.enabled = true;
        p.panel.columns = 2;
        p.panel.rows = 2;
        p.panel.pitch_x = 60.0;
        p.panel.pitch_y = 40.0;
        p.panel.rail = 3.0;
        Ok(p)
    }

    #[test]
    fn panel_gerber_carries_part_array_attribute() -> Result<(), String> {
        let p = sample_board_with_two_by_two_panel()?;
        let files = panel_fabrication_files(&p)?;
        for name in ["pcb-F.Cu.gbr", "pcb-B.Cu.gbr"] {
            let copper = files.get(name).ok_or("missing copper layer")?;
            assert!(
                copper.contains("%TF.Part,Array*%"),
                "{name} should declare an array panel"
            );
        }
        Ok(())
    }

    fn peg_footprint_project() -> Result<Project, String> {
        let peg = |x: f64, y: f64| pcbcraft_library::FootprintPad {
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
        };
        let thru = |number: &str, x: f64| pcbcraft_library::FootprintPad {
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
        };
        let definition = pcbcraft_library::FootprintDefinition {
            name: "PegConn".into(),
            description: String::new(),
            keywords: String::new(),
            pads: vec![
                thru("1", -2.54),
                thru("2", 2.54),
                peg(-5.0, 5.0),
                peg(5.0, 5.0),
            ],
            graphics: vec![],
            model: None,
            rules: None,
            box_body: None,
            source: None,
            raw_source: String::new(),
            unsupported: vec![],
            retained: Default::default(),
        };
        pcbcraft_doc::validate_footprint_support(&definition)?;
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        let mut component =
            pcbcraft_doc::component_template("resistor", 2, "R1".into(), Point::default())
                .ok_or("template")?;
        component.pins[0].net = Some(1);
        component.pins[1].net = Some(1);
        component.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
            library: "test".into(),
            definition: definition.clone(),
        });
        project.components.push(component);
        let placed: Vec<pcbcraft_doc::Pad> = definition
            .pads
            .iter()
            .map(|g| pcbcraft_doc::Pad {
                number: g.number.clone(),
                offset: g.position,
                diameter: g.size.x.min(g.size.y),
                net: project.components[0]
                    .pins
                    .iter()
                    .find(|p| p.number == g.number)
                    .and_then(|p| p.net),
                castellated: None,
                geometry: Some(g.clone()),
            })
            .collect();
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 3,
            component: 2,
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: placed,
            preserved: Default::default(),
        });
        project.validate()?;
        Ok(project)
    }

    #[test]
    fn gerber_files_footprint_unplated_pegs_export_only_to_npth_drill() -> Result<(), String> {
        let project = peg_footprint_project()?;
        let files = gerber_files(&project)?;
        let plated = &files["pcb-Plated.drl"];
        let npth = &files["pcb-NPTH.drl"];
        assert!(
            plated.contains("T01C0.800\n"),
            "numbered through-hole pads stay on the plated drill file"
        );
        assert!(
            !plated.contains("X5.000Y5.000\n") && !plated.contains("X15.000Y5.000\n"),
            "peg coordinates must not appear in the plated drill file: {plated}"
        );
        assert!(
            npth.contains("T01C3.000\n"),
            "both pegs share one unplated tool"
        );
        assert!(
            npth.contains("X5.000Y5.000\n") && npth.contains("X15.000Y5.000\n"),
            "peg hits land in the NPTH drill file: {npth}"
        );
        let front = &files["pcb-F.Cu.gbr"];
        assert!(
            !front.contains("X5000000Y5000000D03"),
            "unplated pegs must not flash copper"
        );
        Ok(())
    }

    /// A two layer board fixture for the drawn layer plots: a cut outline with
    /// a hole and a label, and a silk panel mark.
    fn drawn_layer_project() -> Project {
        let mut p = Project::default();
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 1,
            name: "Card Outline".into(),
            kind: pcbcraft_doc::ArtKind::Cut,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![
                pcbcraft_doc::ArtShape::Rect {
                    x: 10.0,
                    y: 10.0,
                    width: 40.0,
                    height: 30.0,
                    rotate: 0.0,
                },
                pcbcraft_doc::ArtShape::Circle {
                    center: Point::new(30.0, 25.0),
                    radius: 3.0,
                },
            ],
        });
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 2,
            name: "Panel Silk".into(),
            kind: pcbcraft_doc::ArtKind::Silk,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![pcbcraft_doc::ArtShape::Line {
                start: Point::new(12.0, 12.0),
                end: Point::new(48.0, 12.0),
            }],
        });
        p
    }

    #[test]
    fn drawn_layers_write_one_file_per_layer() -> Result<(), String> {
        let p = drawn_layer_project();
        let plots = drawn_layer_plots(&p)?;
        let names: Vec<&str> = plots.files.keys().map(|k| k.as_str()).collect();
        assert_eq!(
            names,
            [
                "card-outline.dxf",
                "card-outline.hpg",
                "card-outline.svg",
                "panel-silk.dxf",
                "panel-silk.gbr"
            ],
            "a cut layer gets a mill path and a silk layer gets a print file"
        );
        assert!(
            plots.skipped.is_empty(),
            "nothing in the fixture needs skipping"
        );
        let gerbers = gerber_files(&p)?;
        assert!(
            gerbers.contains_key("panel-silk.gbr"),
            "the silk print joins the Gerber set"
        );
        let drawing = dxf_board(&p)?;
        assert!(
            drawing.contains("8\ncard-outline\n"),
            "the board DXF carries the drawn cut layer"
        );
        assert!(
            drawing.contains("8\npanel-silk\n"),
            "the board DXF carries the drawn silk layer"
        );
        Ok(())
    }

    #[test]
    fn gerber_files_every_plot_opens_with_file_function_attribute() -> Result<(), String> {
        let project = Project::default();
        project.validate()?;
        let files = gerber_files(&project)?;
        let mut checked = 0usize;
        for (name, text) in &files {
            if !name.ends_with(".gbr") {
                continue;
            }
            let header: String = text.lines().take(24).collect::<Vec<_>>().join("\n");
            assert!(
                header.contains("%TF.FileFunction,"),
                "{name} should open with its file function attribute"
            );
            checked += 1;
        }
        assert!(
            checked >= 10,
            "copper, mask, paste, silk, edge, drill map and assembly layers were checked"
        );
        Ok(())
    }

    #[test]
    fn gerber_files_plated_and_unplated_drill_files_list_only_their_tools() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 8,
            name: "N1".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 4,
            net: 8,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 2,
            position: Point::new(15.0, 5.0),
            diameter: 3.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        let plated = &files["pcb-Plated.drl"];
        let npth = &files["pcb-NPTH.drl"];
        assert!(plated.contains("T01C0.300\n") && !plated.contains("T01C3.000\n"));
        assert!(npth.contains("T01C3.000\n") && !npth.contains("0.300"));
        Ok(())
    }

    #[test]
    fn plated_and_unplated_holes_leave_in_separate_drill_files() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "N1".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 2,
            net: 1,
            position: Point::new(30.0, 20.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 3,
            position: Point::new(5.0, 5.0),
            diameter: 3.2,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        let plated = &files["pcb-Plated.drl"];
        let npth = &files["pcb-NPTH.drl"];
        for text in [plated.as_str(), npth.as_str()] {
            assert!(text.starts_with("M48\n"));
            assert!(!text.contains("FMAT") && !text.contains(",TZ"));
            assert!(text.ends_with("M30\n"));
        }
        let (p_tools, p_hits) = parse_excellon_drill(plated)?;
        let (n_tools, n_hits) = parse_excellon_drill(npth)?;
        assert_eq!(p_tools.len(), 1);
        assert_eq!(n_tools.len(), 1);
        assert!((p_tools[0].diameter_mm - 0.3).abs() < 1e-6);
        assert!((n_tools[0].diameter_mm - 3.2).abs() < 1e-6);
        assert_eq!(p_hits.len(), 1);
        assert_eq!(n_hits.len(), 1);
        assert!((p_hits[0].x_mm - 30.0).abs() < 1e-6 && (p_hits[0].y_mm - 20.0).abs() < 1e-6);
        assert!((n_hits[0].x_mm - 5.0).abs() < 1e-6 && (n_hits[0].y_mm - 5.0).abs() < 1e-6);
        let map = parse_gerber_layer(&files["pcb-DrillMap.gbr"], "pcb-DrillMap.gbr")?;
        assert_eq!(map.kind, PlotLayerKind::DrillMap);
        Ok(())
    }

    #[test]
    fn drill_map_plot_carries_one_legend_row_per_tool() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 8,
            name: "N1".into(),
            ..Default::default()
        });
        project.board.vias.push(pcbcraft_doc::Via {
            id: 4,
            net: 8,
            position: Point::new(5.0, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        project.board.holes.push(pcbcraft_doc::Hole {
            id: 2,
            position: Point::new(15.0, 5.0),
            diameter: 3.0,
            end: None,
            screw_head_diameter: None,
            washer_diameter: None,
            standoff_diameter: None,
        });
        project.validate()?;
        let map = drill_map_plot(&project)?;
        assert!(map.contains("G04 LEGEND T1,"));
        assert!(map.contains("G04 LEGEND T2,"));
        Ok(())
    }

    const PANEL_MOUSE_BITE_DIAMETER_MM: f64 = 0.6;
    const PANEL_TOOLING_DIAMETER_MM: f64 = 3.0;

    fn excellon_hit_count(text: &str) -> Result<usize, String> {
        let (_, hits) = parse_excellon_drill(text)?;
        Ok(hits.len())
    }

    fn classify_npth_hits(text: &str) -> Result<(usize, usize, usize), String> {
        let (tools, hits) = parse_excellon_drill(text)?;
        let diameter_mm = |tool: u32| -> Option<f64> {
            tools
                .iter()
                .find(|t| t.number == tool)
                .map(|t| t.diameter_mm)
        };
        let mut board_hits = 0usize;
        let mut breakout_hits = 0usize;
        let mut tooling_hits = 0usize;
        for hit in &hits {
            let Some(d) = diameter_mm(hit.tool) else {
                continue;
            };
            if (d - PANEL_MOUSE_BITE_DIAMETER_MM).abs() < 0.05 {
                breakout_hits += 1;
            } else if (d - PANEL_TOOLING_DIAMETER_MM).abs() < 0.05 {
                tooling_hits += 1;
            } else {
                board_hits += 1;
            }
        }
        Ok((board_hits, breakout_hits, tooling_hits))
    }

    #[test]
    fn panel_two_by_two_sample_board_drill_and_placement() -> Result<(), String> {
        let p = sample_board_with_two_by_two_panel()?;
        let single = gerber_files(&p)?;
        let single_plated = excellon_hit_count(
            single
                .get("pcb-Plated.drl")
                .ok_or("single board plated drill missing")?,
        )?;
        let single_npth = excellon_hit_count(
            single
                .get("pcb-NPTH.drl")
                .ok_or("single board unplated drill missing")?,
        )?;
        let files = panel_fabrication_files(&p)?;
        assert!(
            !files.contains_key("pcb-Drill.drl"),
            "the panel set ships the split drill files only"
        );
        let drill = files
            .get("pcb-NPTH.drl")
            .ok_or("panel unplated drill file missing")?;
        assert!(
            drill.contains("MechanicalDrill,Breakout"),
            "breakaway holes must carry the breakout aperture function"
        );
        assert!(
            drill.contains("MechanicalDrill,Tooling"),
            "tooling holes must carry the tooling aperture function"
        );
        let panel_plated = excellon_hit_count(
            files
                .get("pcb-Plated.drl")
                .ok_or("panel plated drill missing")?,
        )?;
        assert_eq!(
            panel_plated,
            single_plated * 4,
            "panel plated hits are four copies of the board drills"
        );
        let (panel_board_npth, breakout_hits, tooling_hits) = classify_npth_hits(drill)?;
        assert_eq!(
            panel_board_npth,
            single_npth * 4,
            "panel repeats each board unplated hit on every copy"
        );
        assert!(
            breakout_hits > 0 && tooling_hits > 0,
            "breakaway and tooling holes sit outside the four board copies"
        );
        let placement = panel_placement_text(&p)?;
        for reference in ["J1", "R1", "D1"] {
            for suffix in 1u8..=4 {
                let line_ref = format!("{reference}_{suffix}");
                let count = placement.matches(&line_ref).count();
                assert_eq!(
                    count, 1,
                    "placement lists {line_ref} exactly once among four copies"
                );
            }
        }
        assert!(
            !placement.contains("FID"),
            "board fiducials must not be duplicated into panel placement"
        );
        Ok(())
    }

    #[test]
    fn drawn_layer_dxf_reads_back_with_the_same_figures() -> Result<(), String> {
        let p = drawn_layer_project();
        let plots = drawn_layer_plots(&p)?;
        let text = plots
            .files
            .get("card-outline.dxf")
            .ok_or("the cut layer writes a DXF")?;
        assert!(
            text.contains("$INSUNITS\n70\n4\n"),
            "a mill plot declares millimetres"
        );
        let entities = dxf_entities(text)?;
        assert_eq!(entities.len(), 2, "an outline and a hole");
        assert!(
            entities.iter().all(|e| e.layer == "card-outline"),
            "every figure keeps the layer name"
        );
        let outline = entities
            .iter()
            .find_map(|e| match &e.shape {
                DxfShape::Polyline { points, closed } if *closed => Some(points.clone()),
                _ => None,
            })
            .ok_or("the rectangle reads back as a closed polyline")?;
        assert_eq!(outline.len(), 4, "four corners");
        for (got, want) in outline.iter().zip([
            Point::new(10.0, 10.0),
            Point::new(50.0, 10.0),
            Point::new(50.0, 40.0),
            Point::new(10.0, 40.0),
        ]) {
            assert!(
                (got.x - want.x).abs() < 0.001 && (got.y - want.y).abs() < 0.001,
                "corner {got:?} should be {want:?}"
            );
        }
        let hole = entities
            .iter()
            .find_map(|e| match &e.shape {
                DxfShape::Circle { center, radius } => Some((*center, *radius)),
                _ => None,
            })
            .ok_or("the hole stays a true circle")?;
        assert!(
            (hole.0.x - 30.0).abs() < 0.001
                && (hole.0.y - 25.0).abs() < 0.001
                && (hole.1 - 3.0).abs() < 0.001,
            "the hole keeps its centre and radius"
        );
        Ok(())
    }

    #[test]
    fn drawn_layer_svg_reads_back_with_the_same_figures() -> Result<(), String> {
        let p = drawn_layer_project();
        let plots = drawn_layer_plots(&p)?;
        let text = plots
            .files
            .get("card-outline.svg")
            .ok_or("the cut layer writes an SVG")?;
        assert!(
            text.contains("width=\"51.000mm\"") && text.contains("height=\"41.000mm\""),
            "a laser plot is sized in millimetres"
        );
        assert!(
            text.contains("stroke=\"#0000ff\""),
            "cut lines stay blue, the usual laser rule"
        );
        let entities = svg_entities(text)?;
        assert_eq!(entities.len(), 2, "an outline and a hole");
        let outline = entities
            .iter()
            .find_map(|e| match &e.shape {
                SvgShape::Polyline { points, closed } if *closed => Some(points.clone()),
                _ => None,
            })
            .ok_or("the rectangle reads back as a closed polygon")?;
        assert_eq!(outline.len(), 4, "four corners");
        for (got, want) in outline.iter().zip([
            Point::new(10.0, 10.0),
            Point::new(50.0, 10.0),
            Point::new(50.0, 40.0),
            Point::new(10.0, 40.0),
        ]) {
            assert!(
                (got.x - want.x).abs() < 0.001 && (got.y - want.y).abs() < 0.001,
                "corner {got:?} should be {want:?}"
            );
        }
        let hole = entities
            .iter()
            .find_map(|e| match &e.shape {
                SvgShape::Circle { center, radius } => Some((*center, *radius)),
                _ => None,
            })
            .ok_or("the hole stays a true circle")?;
        assert!(
            (hole.0.x - 30.0).abs() < 0.001
                && (hole.0.y - 25.0).abs() < 0.001
                && (hole.1 - 3.0).abs() < 0.001,
            "the hole keeps its centre and radius, got {hole:?} in {text}"
        );
        Ok(())
    }

    #[test]
    fn drawn_layer_file_names_cannot_leave_the_folder() -> Result<(), String> {
        let mut p = Project::default();
        for (id, name) in [
            (1, "../../etc/passwd"),
            (2, "Card Outline"),
            (3, "card/outline"),
        ] {
            p.board.user_layers.push(pcbcraft_doc::ArtLayer {
                side: Default::default(),
                id,
                name: name.into(),
                kind: pcbcraft_doc::ArtKind::Other,
                dotted: false,
                dot_pitch: 1.0,
                dot_size: 0.5,
                visible: true,
                shapes: vec![pcbcraft_doc::ArtShape::Line {
                    start: Point::new(1.0, 1.0),
                    end: Point::new(2.0, 2.0),
                }],
            });
        }
        let plots = drawn_layer_plots(&p)?;
        for name in plots.files.keys() {
            assert!(
                !name.contains('/') && !name.contains('\\') && !name.contains(".."),
                "{name} must stay inside the output folder"
            );
            assert!(
                name.chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.'),
                "{name} holds only safe characters"
            );
        }
        assert!(
            plots.files.contains_key("etc-passwd.dxf"),
            "a path-like name reduces to a plain stem"
        );
        assert!(
            plots.files.contains_key("card-outline.dxf")
                && plots.files.contains_key("card-outline-3.dxf"),
            "two names that reduce alike are told apart by the layer id"
        );
        let mut blank = Project::default();
        blank.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 9,
            name: "///".into(),
            kind: pcbcraft_doc::ArtKind::Other,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![pcbcraft_doc::ArtShape::Line {
                start: Point::new(1.0, 1.0),
                end: Point::new(2.0, 2.0),
            }],
        });
        let blank = drawn_layer_plots(&blank)?;
        assert!(
            blank.files.contains_key("layer-9.dxf"),
            "a name with no usable characters falls back to the layer id"
        );
        Ok(())
    }

    #[test]
    fn drill_chart_csv_lists_footprint_pegs_as_unplated() -> Result<(), String> {
        let project = peg_footprint_project()?;
        let text = drill_chart_csv(&project)?;
        assert!(
            text.contains("T1,0.800,0.000,yes,2"),
            "numbered pads are plated hits"
        );
        assert!(
            text.contains("T2,3.000,0.000,no,2"),
            "locating pegs are unplated hits"
        );
        Ok(())
    }

    #[test]
    fn mask_art_is_written_as_positive_other_not_soldermask() -> Result<(), String> {
        let mut p = Project::default();
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 4,
            name: "Ink Mask".into(),
            kind: pcbcraft_doc::ArtKind::Mask,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![pcbcraft_doc::ArtShape::Line {
                start: Point::new(5.0, 5.0),
                end: Point::new(15.0, 5.0),
            }],
        });
        let plots = drawn_layer_plots(&p)?;
        let text = plots
            .files
            .get("ink-mask.gbr")
            .ok_or("a mask layer writes a Gerber")?;
        assert!(
            text.contains("%TF.FileFunction,Other,Ink_Mask*%"),
            "mask art is an other layer, not a negative soldermask image"
        );
        assert!(
            text.contains("%TF.FilePolarity,Positive*%"),
            "drawn mask figures are ink, so the polarity is positive"
        );
        assert!(
            !text.contains("Soldermask"),
            "a positive ink layer must never be labelled as a soldermask"
        );
        assert!(
            text.contains("G04 solder mask drawn layer \"Ink Mask\", top side"),
            "the header names the layer and its side"
        );
        Ok(())
    }

    #[test]
    fn perforation_plot_uses_physical_pitch() -> Result<(), String> {
        let mut p = Project::default();
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 5,
            name: "Snap Line".into(),
            kind: pcbcraft_doc::ArtKind::Perforation,
            dotted: true,
            dot_pitch: 2.0,
            dot_size: 0.4,
            visible: true,
            shapes: vec![pcbcraft_doc::ArtShape::Line {
                start: Point::new(0.0, 0.0),
                end: Point::new(10.0, 0.0),
            }],
        });
        let plots = drawn_layer_plots(&p)?;
        let dxf = plots
            .files
            .get("snap-line.dxf")
            .ok_or("a perforation writes a mill path")?;
        let entities = dxf_entities(dxf)?;
        assert_eq!(
            entities.len(),
            6,
            "a ten millimetre line at a two millimetre pitch is six holes"
        );
        for (i, entity) in entities.iter().enumerate() {
            let DxfShape::Circle { center, radius } = &entity.shape else {
                return Err("each perforation mark is a drilled circle".into());
            };
            assert!(
                (center.x - i as f64 * 2.0).abs() < 0.001,
                "hole {i} sits at {} millimetres",
                i as f64 * 2.0
            );
            assert!(
                (radius - 0.2).abs() < 0.001,
                "the dot size is a real diameter, not screen pixels"
            );
        }
        let pen = plots
            .files
            .get("snap-line.hpg")
            .ok_or("a perforation writes a pen path")?;
        assert!(
            pen.matches("PD").count() == 6,
            "the pen path marks the same six holes"
        );
        assert!(
            pen.contains("PU0,0;PD0,0;"),
            "the first mark sits at the origin, forty units per millimetre"
        );
        Ok(())
    }

    #[test]
    fn text_on_a_cut_layer_is_reported_when_skipped() -> Result<(), String> {
        let mut p = Project::default();
        p.board.user_layers.push(pcbcraft_doc::ArtLayer {
            side: Default::default(),
            id: 6,
            name: "Labels".into(),
            kind: pcbcraft_doc::ArtKind::Cut,
            dotted: false,
            dot_pitch: 1.0,
            dot_size: 0.5,
            visible: true,
            shapes: vec![
                pcbcraft_doc::ArtShape::Line {
                    start: Point::new(1.0, 1.0),
                    end: Point::new(5.0, 1.0),
                },
                pcbcraft_doc::ArtShape::Text {
                    at: Point::new(2.0, 3.0),
                    text: "A1".into(),
                    size: 1.5,
                    rotate: 0.0,
                },
            ],
        });
        let plots = drawn_layer_plots(&p)?;
        assert_eq!(
            plots.skipped,
            ["text \"A1\" on layer Labels"],
            "a machine path cannot follow a filled glyph, so the job says so"
        );
        let note = plots.skipped_note().ok_or("a skipped figure is reported")?;
        assert!(
            note.contains("1 figure(s) skipped") && note.contains("\"A1\""),
            "the note names the figure and the layer"
        );
        let dxf = plots
            .files
            .get("labels.dxf")
            .ok_or("the layer still plots")?;
        assert!(
            dxf.contains("0\nTEXT\n8\nlabels\n"),
            "DXF keeps text as text so printer software can convert it"
        );
        let pen = plots.files.get("labels.hpg").ok_or("pen path")?;
        assert!(!pen.contains("A1"), "the pen path leaves the label out");
        Ok(())
    }

    #[test]
    fn mask_and_paste_layers_export_for_smd_pads_with_rules_margins() -> Result<(), String> {
        let smd = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 0.5),
            layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        };
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "C1".into(),
            value: "cap".into(),
            kind: "capacitor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(0.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "C0402".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![smd.clone()],
                    graphics: vec![],
                    model: None,
                    rules: Some(pcbcraft_library::FootprintRules {
                        clearance: None,
                        mask_margin: Some(0.1),
                        paste_margin: Some(-0.02),
                        keepouts: Vec::new(),
                    }),
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(12.0, 8.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 0.5,
                net: None,
                castellated: None,
                geometry: Some(smd),
            }],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        assert!(files["pcb-F.Mask.gbr"].contains("%TF.FileFunction,Soldermask,Top*%"));
        assert!(files["pcb-F.Paste.gbr"].contains("%TF.FileFunction,Paste,Top*%"));
        assert!(files["pcb-F.Paste.gbr"].contains("D03*"));
        Ok(())
    }
    #[test]
    fn the_bundle_paste_opening_shrinks_by_a_negative_paste_margin() -> Result<(), String> {
        // Case 1: negative paste margin shrinks the opening.
        let smd = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "smd".into(),
            shape: "rect".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.0, 0.5),
            layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
            drill: None,
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: None,
            polygon: Vec::new(),
        };
        let mut project = Project::default();
        project.components.push(pcbcraft_doc::Component {
            sheet: 0,
            id: 1,
            reference: "C1".into(),
            value: "cap".into(),
            kind: "capacitor".into(),
            position: Point::new(10.0, 10.0),
            rotation: 0.0,
            pins: vec![pcbcraft_doc::Pin {
                number: "1".into(),
                name: String::new(),
                offset: Point::new(0.0, 0.0),
                net: None,
                electrical_type: "passive".into(),
                direction: None,
                unit: 1,
                appearances: Default::default(),
            }],
            units: vec![],
            library_symbol: None,
            library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "C0402".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![smd.clone()],
                    graphics: vec![],
                    model: None,
                    rules: Some(pcbcraft_library::FootprintRules {
                        clearance: None,
                        mask_margin: Some(0.1),
                        paste_margin: Some(-0.02),
                        keepouts: Vec::new(),
                    }),
                    raw_source: String::new(),
                    unsupported: vec![],
                    box_body: Default::default(),
                    source: None,
                    retained: Default::default(),
                },
            }),
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            instance: Default::default(),
            part: None,
            prototype: Default::default(),
            sourcing: Default::default(),
        });
        project.board.footprints.push(pcbcraft_doc::Footprint {
            id: 2,
            component: 1,
            position: Point::new(12.0, 8.0),
            rotation: 0.0,
            locked: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 0.5,
                net: None,
                castellated: None,
                geometry: Some(smd.clone()),
            }],
            preserved: Default::default(),
            side: Default::default(),
        });
        project.validate()?;
        let files = gerber_files(&project)?;
        // 1.0 x 0.5 mm pad with -0.02 margin -> 0.960 x 0.460 mm opening.
        assert!(
            files["pcb-F.Paste.gbr"].contains("R,0.960X0.460"),
            "paste file must contain the shrunk aperture: {}",
            files["pcb-F.Paste.gbr"]
        );
        assert!(
            !files["pcb-F.Paste.gbr"].contains("R,1.000X0.500"),
            "paste file must not contain the ungrown aperture: {}",
            files["pcb-F.Paste.gbr"]
        );

        // Case 2: no paste margin gives the pad size.
        let mut project2 = project.clone();
        if let Some(ref mut lf) = project2.components[0].library_footprint {
            lf.definition.rules = Some(pcbcraft_library::FootprintRules {
                clearance: None,
                mask_margin: Some(0.1),
                paste_margin: None,
                keepouts: Vec::new(),
            });
        }
        project2.validate()?;
        let files2 = gerber_files(&project2)?;
        assert!(
            files2["pcb-F.Paste.gbr"].contains("R,1.000X0.500"),
            "no margin must give the pad size: {}",
            files2["pcb-F.Paste.gbr"]
        );

        // Case 3: inch project with negative margin.
        // 960 um -> 0.0378 inch -> "0.038"; 460 um -> 0.0181 inch -> "0.018".
        let mut project3 = project.clone();
        project3.unit = "inch".into();
        project3.validate()?;
        let files3 = gerber_files(&project3)?;
        assert!(
            files3["pcb-F.Paste.gbr"].contains("R,0.038X0.018"),
            "inch project must show scaled aperture: {}",
            files3["pcb-F.Paste.gbr"]
        );

        Ok(())
    }

    #[test]
    fn examples_validate_after_load() -> Result<(), String> {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for entry in std::fs::read_dir(&dir).map_err(|e| e.to_string())? {
            let path = entry.map_err(|e| e.to_string())?.path();
            if path.extension().is_some_and(|e| e == "pcbcraft") {
                load(&path)?;
            }
        }
        Ok(())
    }

    #[test]
    fn fab_readme_lists_every_output_file_and_stackup_summary() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records.push(pcbcraft_doc::LayerRecord {
            name: "L1".into(),
            kind: "copper".into(),
            thickness: 0.035,
            copper_role: None,
            ..Default::default()
        });
        project
            .meta
            .insert("contact".into(), "fab@example.test".into());
        project.validate()?;
        let files = gerber_files(&project)?;
        let readme = &files["README-fabrication.txt"];
        for name in files.keys() {
            assert!(readme.contains(name.as_str()), "readme lists {name}");
        }
        assert!(readme.contains("L1"));
        assert!(readme.contains("fab@example.test"));
        assert!(readme.contains("Via protection: open"));
        Ok(())
    }

    fn six_layer_project() -> Project {
        let mut p = Project::default();
        for i in 1..=6 {
            p.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: format!("L{i}"),
                kind: "copper".into(),
                thickness: 0.035,
                copper_role: None,
                ..Default::default()
            });
            if i < 6 {
                p.board.layer_records.push(pcbcraft_doc::LayerRecord {
                    name: format!("P{i}"),
                    kind: "prepreg".into(),
                    thickness: 0.2,
                    copper_role: None,
                    ..Default::default()
                });
            }
        }
        p.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "N1".into(),
            ..Default::default()
        });
        p
    }

    #[test]
    fn six_layer_three_span_drill_files() -> Result<(), String> {
        let mut project = six_layer_project();
        let via = |id, x, from: Option<u8>, to: Option<u8>| pcbcraft_doc::Via {
            id,
            net: 1,
            position: Point::new(x, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: from.and_then(|i| pcbcraft_doc::Layer::from_index(i).ok()),
            to_layer: to.and_then(|i| pcbcraft_doc::Layer::from_index(i).ok()),
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        };
        project.board.vias.push(via(10, 5.0, None, None));
        project.board.vias.push(via(11, 7.0, None, Some(1)));
        project.board.vias.push(via(12, 9.0, Some(2), Some(3)));
        project.board.via_spans.push((2, 3));
        project.validate()?;
        let files = gerber_files(&project)?;
        let drills: Vec<&String> = files.keys().filter(|k| k.ends_with(".drl")).collect();
        let span_files: Vec<&&String> = drills
            .iter()
            .filter(|k| k.starts_with("pcb-Drill-L"))
            .collect();
        assert_eq!(
            span_files.len(),
            2,
            "blind and buried spans get their own files"
        );
        let blind = files
            .get("pcb-Drill-L1-L2.drl")
            .ok_or("blind drill file missing")?;
        let buried = files
            .get("pcb-Drill-L3-L4.drl")
            .ok_or("buried drill file missing")?;
        assert!(blind.contains("Plated,1,2,Blind"));
        assert!(buried.contains("Plated,3,4,Buried"));
        let through = files
            .get("pcb-Plated.drl")
            .ok_or("through drill file missing")?;
        assert!(through.contains("Plated,1,6,PTH") || through.contains("PTH"));
        assert_eq!(
            through.lines().filter(|l| l.starts_with('X')).count(),
            1,
            "only the through via is in the through file"
        );
        Ok(())
    }

    fn append_oval_slot_fixtures(project: &mut Project) {
        let oval_geometry = || pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "oval".into(),
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            size: Point::new(1.6, 1.6),
            layers: vec!["*.Cu".into(), "*.Mask".into()],
            drill: Some(pcbcraft_library::Drill {
                size: Point::new(0.8, 0.5),
                offset: Point::default(),
            }),
            roundrect_ratio: None,
            raw_source: String::new(),
            chamfer: Default::default(),
            polygon: Default::default(),
        };
        // Every object on a project draws from one id pool: the net is 1 and the vias are 10 to 12.
        let oval_pad = |component: u64| pcbcraft_doc::Footprint {
            id: 10 + component,
            component,
            position: if component == 21 {
                Point::new(10.0, 10.0)
            } else {
                Point::new(30.0, 10.0)
            },
            rotation: if component == 21 { 0.0 } else { 90.0 },
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::new(0.0, 0.0),
                diameter: 1.6,
                net: None,
                geometry: Some(oval_geometry()),
                castellated: Default::default(),
            }],
            locked: Default::default(),
            preserved: Default::default(),
            side: Default::default(),
        };
        for id in 21..=22u64 {
            project.components.push(pcbcraft_doc::Component {
                id,
                reference: format!("J{id}"),
                value: "slot".into(),
                kind: "connector".into(),
                position: Point::new(10.0, 30.0),
                rotation: 0.0,
                pins: vec![pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::new(0.0, 0.0),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: Default::default(),
                }],
                units: vec![],
                library_symbol: None,
                library_footprint: Some(pcbcraft_doc::LibraryFootprint {
                    library: "Slots".into(),
                    definition: pcbcraft_library::FootprintDefinition {
                        name: "SLOT-1".into(),
                        description: String::new(),
                        keywords: String::new(),
                        pads: vec![oval_geometry()],
                        graphics: vec![],
                        source: None,
                        raw_source: String::new(),
                        unsupported: vec![],
                        box_body: Default::default(),
                        model: Default::default(),
                        retained: Default::default(),
                        rules: Default::default(),
                    },
                }),
                fields: vec![],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                instance: Default::default(),
                part: None,
                prototype: Default::default(),
                sheet: Default::default(),
                sourcing: Default::default(),
            });
            project.board.footprints.push(oval_pad(id));
        }
    }

    fn assert_fabrication_plot_drills(pkg: &PlotPackage) -> Result<(), String> {
        let round: Vec<_> = pkg
            .drill_hits
            .iter()
            .filter(|h| h.slot_end.is_none())
            .collect();
        assert_eq!(
            round.len(),
            3,
            "through, blind and buried plated holes should load"
        );
        let has_round = |x: f64, y: f64| {
            round
                .iter()
                .any(|h| (h.x_mm - x).abs() < 1e-3 && (h.y_mm - y).abs() < 1e-3)
        };
        assert!(has_round(5.0, 5.0), "through plated hole");
        assert!(has_round(7.0, 5.0), "blind plated hole");
        assert!(has_round(9.0, 5.0), "buried plated hole");
        let slots: Vec<_> = pkg
            .drill_hits
            .iter()
            .filter(|h| h.slot_end.is_some())
            .collect();
        assert_eq!(slots.len(), 2, "both routed oval slots should load");
        let has_slot = |sx: f64, sy: f64, ex: f64, ey: f64| {
            slots.iter().any(|h| {
                h.slot_end.is_some_and(|end| {
                    let near = |p: (f64, f64), q: (f64, f64)| {
                        (p.0 - q.0).abs() < 1e-3 && (p.1 - q.1).abs() < 1e-3
                    };
                    // A slot is the same cut from either end.
                    let start = (h.x_mm, h.y_mm);
                    (near(start, (sx, sy)) && near(end, (ex, ey)))
                        || (near(start, (ex, ey)) && near(end, (sx, sy)))
                })
            })
        };
        assert!(
            has_slot(9.85, 10.0, 10.15, 10.0),
            "the unrotated slot ends should load"
        );
        assert!(
            has_slot(30.0, 9.85, 30.0, 10.15),
            "the rotated slot ends should load"
        );
        assert!(
            pkg.drill_tools
                .iter()
                .any(|t| (t.diameter_mm - 0.3).abs() < 1e-6),
            "0.300 mm drill tools should appear"
        );
        assert!(
            pkg.drill_tools
                .iter()
                .any(|t| (t.diameter_mm - 0.5).abs() < 1e-6),
            "0.500 mm rout tool should appear"
        );
        let hits_03: usize = pkg
            .drill_tools
            .iter()
            .filter(|t| (t.diameter_mm - 0.3).abs() < 1e-6)
            .map(|t| t.hit_count)
            .sum();
        assert_eq!(
            hits_03, 3,
            "each span drill file should keep its round hit count"
        );
        let rout_tool = pkg
            .drill_tools
            .iter()
            .find(|t| (t.diameter_mm - 0.5).abs() < 1e-6)
            .ok_or_else(|| "rout tool missing from the loaded package".to_string())?;
        assert_eq!(rout_tool.hit_count, 2, "both slots share the rout tool");
        Ok(())
    }

    #[test]
    fn fabrication_plot_loads_plated_blind_and_rout_slots_from_folder_and_zip() -> Result<(), String>
    {
        let mut project = six_layer_project();
        let via = |id, x, from: Option<u8>, to: Option<u8>| pcbcraft_doc::Via {
            id,
            net: 1,
            position: Point::new(x, 5.0),
            diameter: 0.6,
            drill: 0.3,
            from_layer: from.and_then(|i| pcbcraft_doc::Layer::from_index(i).ok()),
            to_layer: to.and_then(|i| pcbcraft_doc::Layer::from_index(i).ok()),
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        };
        project.board.vias.push(via(10, 5.0, None, None));
        project.board.vias.push(via(11, 7.0, None, Some(1)));
        project.board.vias.push(via(12, 9.0, Some(2), Some(3)));
        project.board.via_spans.push((2, 3));
        append_oval_slot_fixtures(&mut project);
        project.validate()?;
        let files = gerber_files(&project)?;
        assert!(
            files.contains_key("pcb-Rout.drl"),
            "oval slots should write a rout drill file"
        );
        assert!(
            files.contains_key("pcb-Drill-L1-L2.drl"),
            "a blind span should write its own drill file"
        );
        let plot_names: Vec<_> = files
            .keys()
            .filter(|name| name.ends_with(".gbr") || name.ends_with(".drl"))
            .cloned()
            .collect();
        let dir = std::env::temp_dir().join(format!("plot-load-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for name in &plot_names {
            let text = files
                .get(name)
                .ok_or_else(|| format!("missing export file {name}"))?;
            std::fs::write(dir.join(name), text).map_err(|e| e.to_string())?;
        }
        let from_folder = load_plot_folder(&dir)?;
        assert_fabrication_plot_drills(&from_folder)?;
        let entries: Vec<(String, Vec<u8>)> = plot_names
            .iter()
            .map(|name| {
                let text = files.get(name).ok_or_else(|| format!("missing {name}"))?;
                Ok((name.clone(), text.as_bytes().to_vec()))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let zip = zip_entries(&entries)?;
        let from_zip = load_plot_zip(&zip)?;
        assert_fabrication_plot_drills(&from_zip)?;
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn step_board_names_each_datum_with_its_coordinates() -> Result<(), String> {
        let mut project = Project::default();
        project.board.datums.push(pcbcraft_doc::Datum {
            id: 900,
            name: "A".into(),
            position: Point::new(4.25, 6.5),
            hole: None,
        });
        project.board.datums.push(pcbcraft_doc::Datum {
            id: 901,
            name: "B-2".into(),
            position: Point::new(20.0, 10.0),
            hole: None,
        });
        let step = step_board(&project)?;
        let lookup = |id: &str| -> Option<&str> {
            let prefix = format!("#{id} = ");
            step.lines().find_map(|l| l.strip_prefix(prefix.as_str()))
        };
        for (name, x, y) in [("A", 4.25, 6.5), ("B-2", 20.0, 10.0)] {
            let label = format!("'DATUM_{name}'");
            let placement = step
                .lines()
                .find(|l| l.contains("AXIS2_PLACEMENT_3D") && l.contains(&label))
                .ok_or("placement missing")?;
            let point_ref = placement
                .split("',#")
                .nth(1)
                .and_then(|r| r.split(',').next())
                .ok_or("point reference missing")?;
            let point = lookup(point_ref).ok_or("point line missing")?;
            assert!(point.starts_with(&format!("CARTESIAN_POINT({label}")));
            let nums: Vec<f64> = point
                .split_once(",(")
                .ok_or("coordinates missing")?
                .1
                .trim_end_matches(");")
                .trim_end_matches(')')
                .split(',')
                .filter_map(|n| n.parse().ok())
                .collect();
            assert_eq!(nums.len(), 3);
            assert!((nums[0] - x).abs() < 1e-3 && (nums[1] - y).abs() < 1e-3);
        }
        Ok(())
    }

    #[test]
    fn board_pdf_draws_each_datum_name() -> Result<(), String> {
        let mut project = Project::default();
        project.board.datums.push(pcbcraft_doc::Datum {
            id: 900,
            name: "MOUNT_A".into(),
            position: Point::new(5.0, 5.0),
            hole: None,
        });
        let pdf = pdf_document(&project, "pcb")?;
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("MOUNT_A"));
        let plain = pdf_document(&Project::default(), "pcb")?;
        assert!(!String::from_utf8_lossy(&plain).contains("MOUNT_A"));
        Ok(())
    }

    #[test]
    fn svg_and_dxf_show_datums() -> Result<(), String> {
        let mut project = Project::default();
        project.board.datums.push(pcbcraft_doc::Datum {
            id: 900,
            name: "MOUNT_A".into(),
            position: Point::new(5.0, 5.0),
            hole: None,
        });
        assert!(svg(&project, "pcb")?.contains(">MOUNT_A</text>"));
        let dxf = dxf_board(&project)?;
        assert!(dxf.contains("DATUMS"));
        assert!(dxf.contains("MOUNT_A"));
        assert!(!dxf_board(&Project::default())?.contains("DATUMS"));
        Ok(())
    }
    fn covering_fixture(
        default: pcbcraft_doc::ViaCovering,
        own: Option<pcbcraft_doc::ViaCovering>,
    ) -> Result<Project, String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            ..Default::default()
        });
        project.board.via_covering_default = default;
        for (id, x, covering) in [(10, 10.0, own), (11, 20.0, None)] {
            project.board.vias.push(pcbcraft_doc::Via {
                id,
                net: 1,
                position: Point::new(x, 10.0),
                diameter: 0.6,
                drill: 0.3,
                from_layer: None,
                to_layer: None,
                covering,
                backdrill: Default::default(),
                covering_bottom: Default::default(),
                preserved: Default::default(),
            });
        }
        project.validate()?;
        Ok(project)
    }
    #[test]
    fn tented_via_has_no_mask_opening_and_open_via_keeps_it() -> Result<(), String> {
        use pcbcraft_doc::ViaCovering;
        let openings =
            |files: &BTreeMap<String, String>| files["pcb-F.Mask.gbr"].matches("G36*").count();
        let open = gerber_files(&covering_fixture(ViaCovering::Open, None)?)?;
        assert_eq!(openings(&open), 2, "both open vias keep their opening");
        let one_tented = gerber_files(&covering_fixture(
            ViaCovering::Open,
            Some(ViaCovering::Tented),
        )?)?;
        assert_eq!(
            openings(&one_tented),
            1,
            "the tented via loses its opening, the open one keeps it"
        );
        let tented = gerber_files(&covering_fixture(ViaCovering::Tented, None)?)?;
        assert_eq!(
            openings(&tented),
            0,
            "a tented board default closes every via"
        );
        assert_eq!(
            tented["pcb-B.Mask.gbr"].matches("G36*").count(),
            0,
            "the back mask closes too"
        );
        let own_open = gerber_files(&covering_fixture(
            ViaCovering::Tented,
            Some(ViaCovering::Open),
        )?)?;
        assert_eq!(openings(&own_open), 1, "a via's own open beats the default");
        Ok(())
    }
    #[test]
    fn readme_names_the_via_protection_policy() -> Result<(), String> {
        use pcbcraft_doc::ViaCovering;
        let files = gerber_files(&covering_fixture(ViaCovering::Tented, None)?)?;
        let readme = &files["README-fabrication.txt"];
        assert!(readme.contains("Via protection: tented\n"), "{readme}");
        assert!(!readme.contains("override"), "no overrides, none listed");
        let files = gerber_files(&covering_fixture(
            ViaCovering::Tented,
            Some(ViaCovering::FilledCapped),
        )?)?;
        let readme = &files["README-fabrication.txt"];
        assert!(
            readme.contains("Via protection override: 1 filled and capped"),
            "{readme}"
        );
        Ok(())
    }
    #[test]
    fn drill_file_marks_via_tools_with_the_via_attribute_and_covering() -> Result<(), String> {
        use pcbcraft_doc::ViaCovering;
        let files = gerber_files(&covering_fixture(
            ViaCovering::Tented,
            Some(ViaCovering::Plugged),
        )?)?;
        let drill = &files["pcb-Plated.drl"];
        assert!(
            drill.contains("; #@! TA.AperFunction,Plated,PTH,ViaDrill,Ib\n"),
            "{drill}"
        );
        assert!(
            drill.contains("; #@! TA.AperFunction,Plated,PTH,ViaDrill,IIIb\n"),
            "{drill}"
        );
        assert!(
            !drill.contains("; via protection:"),
            "covering travels in the tool attribute: {drill}"
        );
        assert_eq!(
            drill.matches("; #@! TD\n").count(),
            2,
            "each via tool clears its attribute so later tools do not inherit it"
        );
        assert_eq!(
            drill.matches("\nT01C0.300\n").count() + drill.matches("\nT02C0.300\n").count(),
            2,
            "one tool per covering: {drill}"
        );
        Ok(())
    }
    fn pour_board() -> Result<Project, String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 40.0;
        p.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "GND".into(),
            private: false,
            ..Default::default()
        });
        let ring = |x0: f64, y0: f64, x1: f64, y1: f64| {
            vec![
                Point::new(x0, y0),
                Point::new(x1, y0),
                Point::new(x1, y1),
                Point::new(x0, y1),
                Point::new(x0, y0),
            ]
        };
        p.board.zones.push(pcbcraft_doc::CopperZone {
            id: 10,
            net: 1,
            layer: pcbcraft_doc::Layer::Front,
            outline: ring(5.0, 5.0, 35.0, 35.0),
            cutouts: vec![],
            filled: true,
            kind: None,
            pour: None,
            preserved: Default::default(),
        });
        p.validate()?;
        Ok(p)
    }
    fn front_copper(p: &Project) -> Result<String, String> {
        gerber_files(p)?
            .into_iter()
            .find(|(name, _)| name == "pcb-F.Cu.gbr")
            .map(|(_, body)| body)
            .ok_or_else(|| "no front copper file".to_string())
    }
    #[test]
    fn gerber_zone_cutout_is_a_hole_not_a_joined_contour() -> Result<(), String> {
        let mut p = pour_board()?;
        p.board.zones[0].cutouts.push(vec![
            Point::new(15.0, 15.0),
            Point::new(25.0, 15.0),
            Point::new(25.0, 25.0),
            Point::new(15.0, 25.0),
            Point::new(15.0, 15.0),
        ]);
        p.validate()?;
        let front = front_copper(&p)?;
        assert_eq!(front.matches("G36*").count(), 2, "outer region plus hole");
        let clear = front
            .find("%LPC*%")
            .ok_or("no clear polarity for the hole")?;
        let hole = front[clear..].find("G36*").ok_or("hole is not a region")?;
        assert!(hole > 0);
        assert!(front.contains("%LPD*%"), "polarity returns to dark");
        Ok(())
    }
    #[test]
    fn gerber_relief_shows_four_spokes() -> Result<(), String> {
        let mut p = pour_board()?;
        let g = pcbcraft_library::FootprintPad {
            number: "1".into(),
            pad_type: "thru_hole".into(),
            shape: "circle".into(),
            position: Point::default(),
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
        };
        if let Some(mut c) =
            pcbcraft_doc::component_template("resistor", 4, "R4".into(), Point::new(20.0, 20.0))
        {
            c.pins.truncate(1);
            for pin in &mut c.pins {
                pin.net = Some(1);
            }
            c.library_footprint = Some(pcbcraft_doc::LibraryFootprint {
                library: "Test".into(),
                definition: pcbcraft_library::FootprintDefinition {
                    name: "PTH".into(),
                    description: String::new(),
                    keywords: String::new(),
                    pads: vec![g.clone()],
                    graphics: vec![],
                    model: None,
                    rules: None,
                    box_body: None,
                    source: None,
                    raw_source: String::new(),
                    unsupported: vec![],
                    retained: Default::default(),
                },
            });
            p.components.push(c);
        }
        p.board.footprints.push(pcbcraft_doc::Footprint {
            id: 20,
            component: 4,
            position: Point::new(20.0, 20.0),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pcbcraft_doc::Pad {
                number: "1".into(),
                offset: Point::default(),
                diameter: 1.6,
                net: Some(1),
                castellated: None,
                geometry: Some(g),
            }],
            preserved: Default::default(),
        });
        p.validate()?;
        let front = front_copper(&p)?;
        // Four spokes cut the gap ring round the pad into four separate holes.
        assert_eq!(
            front.matches("%LPC*%").count(),
            4,
            "four gaps between four spokes"
        );
        Ok(())
    }
    #[test]
    fn a_project_saved_with_index_derived_bottom_name_opens_on_the_same_layer() -> Result<(), String>
    {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        for (name, thickness) in [
            ("F.Cu", 0.035),
            ("In1.Cu", 0.0175),
            ("In2.Cu", 0.0175),
            ("B.Cu", 0.035),
        ] {
            project.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: name.into(),
                kind: "copper".into(),
                thickness,
                ..Default::default()
            });
        }
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 1,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::from_index(3).map_err(|e| e.to_string())?,
            arc: None,
            preserved: Default::default(),
        });
        let raw = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        let loaded: Project = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        assert_eq!(loaded.board.tracks[0].layer.index(), 3);
        Ok(())
    }

    #[test]
    fn four_layer_project_save_is_byte_stable_on_second_write() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        for (name, thickness) in [
            ("F.Cu", 0.035),
            ("In1.Cu", 0.0175),
            ("In2.Cu", 0.0175),
            ("B.Cu", 0.035),
        ] {
            project.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: name.into(),
                kind: "copper".into(),
                thickness,
                ..Default::default()
            });
        }
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::from_index(3).map_err(|e| e.to_string())?,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("four.pcbcraft");
        save(&project, &path)?;
        let first = std::fs::read(&path).map_err(|e| e.to_string())?;
        let text = String::from_utf8(first.clone()).map_err(|e| e.to_string())?;
        assert!(
            text.contains("\"layer\": \"B.Cu\""),
            "bottom copper is written with the stackup name"
        );
        assert!(
            !text.contains("In3.Cu"),
            "index-derived bottom names must not appear"
        );
        let loaded = load(&path)?;
        let again = dir.path().join("four-again.pcbcraft");
        save(&loaded, &again)?;
        let second = std::fs::read(&again).map_err(|e| e.to_string())?;
        assert_eq!(first, second, "a second save must be byte-identical");
        Ok(())
    }

    #[test]
    fn six_layer_project_save_is_byte_stable_on_second_write() -> Result<(), String> {
        let mut project = Project::default();
        project.nets.push(pcbcraft_doc::Net {
            id: 1,
            name: "SIG".into(),
            ..Default::default()
        });
        for i in 1..=6 {
            project.board.layer_records.push(pcbcraft_doc::LayerRecord {
                name: format!("L{i}"),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            });
        }
        project.board.tracks.push(pcbcraft_doc::Track {
            id: 2,
            net: 1,
            start: Point::new(0.0, 0.0),
            end: Point::new(5.0, 0.0),
            width: 0.2,
            layer: pcbcraft_doc::Layer::from_index(5).map_err(|e| e.to_string())?,
            arc: None,
            preserved: Default::default(),
        });
        project.validate()?;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("six.pcbcraft");
        save(&project, &path)?;
        let first = std::fs::read(&path).map_err(|e| e.to_string())?;
        let text = String::from_utf8(first.clone()).map_err(|e| e.to_string())?;
        assert!(
            text.contains("\"layer\": \"B.Cu\""),
            "bottom copper takes the bottom name of the stackup"
        );
        assert!(
            !text.contains("In5.Cu"),
            "index-derived bottom names must not appear"
        );
        let loaded = load(&path)?;
        let again = dir.path().join("six-again.pcbcraft");
        save(&loaded, &again)?;
        let second = std::fs::read(&again).map_err(|e| e.to_string())?;
        assert_eq!(first, second, "a second save must be byte-identical");
        Ok(())
    }

    #[test]
    fn an_arced_corner_round_trips_through_save_and_open() -> Result<(), String> {
        let mut project = Project::default();
        project.board.outline = Some(vec![
            Point::new(0.0, 2.0),
            Point::new(20.0, 2.0),
            Point::new(20.0, 22.0),
            Point::new(0.0, 22.0),
        ]);
        project.board.outline_arcs = vec![Some(Point::new(10.0, 0.0)), None, None, None];
        project.board.width = 20.0;
        project.board.height = 22.0;
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let path = dir.path().join("arced.pcbcraft");
        save(&project, &path)?;
        let loaded = load(&path)?;
        assert_eq!(loaded.board.outline_arcs, project.board.outline_arcs);
        assert_eq!(loaded, project);
        assert!(
            loaded.board.edge_ring(0.01).len() > 4,
            "the opened outline still flattens into chords"
        );
        Ok(())
    }
    #[test]
    fn files_without_outline_arcs_open_with_straight_edges() -> Result<(), String> {
        let mut project = Project::default();
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(60.0, 0.0),
            Point::new(60.0, 40.0),
        ]);
        let text = serde_json::to_string(&project).map_err(|e| e.to_string())?;
        assert!(
            !text.contains("outline_arcs"),
            "straight outlines write no arc list"
        );
        let back: Project = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert!(back.board.outline_arcs.is_empty());
        back.validate()
    }

    fn schematic_fixture_dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
    }

    fn schematic_snapshot(project: &Project) -> serde_json::Value {
        let mut components: Vec<String> = project
            .components
            .iter()
            .map(|c| c.reference.clone())
            .collect();
        components.sort();
        let mut nets: Vec<String> = project.nets.iter().map(|n| n.name.clone()).collect();
        nets.sort();
        serde_json::json!({
            "name": project.name,
            "components": components,
            "nets": nets,
            "junctions": project.labels.iter().filter(|l| l.kind == "junction").count(),
            "no_connects": project.no_connects.len(),
            "drawn_wires": project.drawn_wires.len(),
            "sheets": project.sheets.len(),
            "ports": project.ports.len(),
            "bus_labels": project.labels.iter().filter(|l| l.kind == "bus").count(),
        })
    }

    fn load_schematic_golden(name: &str) -> Result<serde_json::Value, String> {
        let path = schematic_fixture_dir().join(name);
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    #[test]
    fn schematic_import_flat_matches_golden_json() -> Result<(), String> {
        let text = std::fs::read_to_string(
            schematic_fixture_dir().join("schematic_import_flat.kicad_sch"),
        )
        .map_err(|e| e.to_string())?;
        let project = read_schematic_interchange(&text)?;
        let snapshot = schematic_snapshot(&project);
        let golden = load_schematic_golden("schematic_import_flat.golden.json")?;
        assert_eq!(snapshot["name"], golden["name"]);
        assert_eq!(snapshot["components"], golden["components"]);
        assert_eq!(snapshot["nets"], golden["nets"]);
        assert_eq!(snapshot["junctions"], golden["junctions"]);
        assert_eq!(snapshot["no_connects"], golden["no_connects"]);
        assert_eq!(snapshot["drawn_wires"], golden["drawn_wires"]);
        Ok(())
    }

    #[test]
    fn schematic_import_hierarchy_matches_golden_json() -> Result<(), String> {
        let path = schematic_fixture_dir().join("schematic_import_hierarchy_root.kicad_sch");
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let project = read_schematic_interchange_path(&path, &text)?;
        let snapshot = schematic_snapshot(&project);
        let golden = load_schematic_golden("schematic_import_hierarchy.golden.json")?;
        assert_eq!(snapshot["components"], golden["components"]);
        assert_eq!(snapshot["nets"], golden["nets"]);
        assert_eq!(snapshot["sheets"], golden["sheets"]);
        assert_eq!(snapshot["ports"], golden["ports"]);
        let net = project
            .nets
            .iter()
            .find(|n| n.name == "IN1")
            .ok_or("missing IN1 net")?;
        let root_pin = project
            .components
            .iter()
            .find(|c| c.reference == "R1")
            .and_then(|c| c.pins.iter().find(|p| p.number == "1"))
            .and_then(|p| p.net);
        let child_pin = project
            .components
            .iter()
            .find(|c| c.reference == "R2")
            .and_then(|c| c.pins.iter().find(|p| p.number == "1"))
            .and_then(|p| p.net);
        if root_pin != Some(net.id) || child_pin != Some(net.id) {
            return Err("cross-page net did not reach both pages".into());
        }
        Ok(())
    }

    #[test]
    fn schematic_import_bus_derives_member_nets() -> Result<(), String> {
        let text =
            std::fs::read_to_string(schematic_fixture_dir().join("schematic_import_bus.kicad_sch"))
                .map_err(|e| e.to_string())?;
        let project = read_schematic_interchange(&text)?;
        let golden = load_schematic_golden("schematic_import_bus.golden.json")?;
        let mut nets: Vec<String> = project.nets.iter().map(|n| n.name.clone()).collect();
        nets.sort();
        assert_eq!(
            serde_json::to_value(&nets).map_err(|e| e.to_string())?,
            golden["member_nets"]
        );
        let bus_labels = golden["bus_labels"]
            .as_u64()
            .ok_or("golden bus_labels missing")? as usize;
        assert_eq!(
            project.labels.iter().filter(|l| l.kind == "bus").count(),
            bus_labels
        );
        Ok(())
    }

    #[test]
    fn schematic_import_malformed_refuses_with_line_number() -> Result<(), String> {
        let err = read_schematic_interchange("(kicad_sch (version 20250114)\n(broken")
            .err()
            .ok_or("malformed schematic should be refused")?;
        if !err.contains("line") {
            return Err(format!("malformed import should name a line number: {err}"));
        }
        Ok(())
    }

    #[test]
    fn schematic_import_legacy_cache_library_refused() -> Result<(), String> {
        let text = std::fs::read_to_string(
            schematic_fixture_dir().join("schematic_import_legacy.kicad_sch"),
        )
        .map_err(|e| format!("legacy fixture missing: {e}"))?;
        let err = read_schematic_interchange(&text)
            .err()
            .ok_or("legacy schematic should be refused")?;
        if !err.contains("embedded symbol definitions") {
            return Err(format!("legacy file should be refused plainly: {err}"));
        }
        Ok(())
    }

    #[test]
    fn bom_artifact_groups_four_resistors_and_lists_dnp() -> Result<(), String> {
        let mut project = Project::default();
        for (id, reference) in [(1, "R1"), (2, "R2"), (3, "R3"), (4, "R4"), (5, "R5")] {
            project.components.push(pcbcraft_doc::Component {
                sourcing: Default::default(),
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: "10k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        appearances: vec![],
                        name: String::new(),
                        unit: 1,
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![
                    pcbcraft_doc::ComponentField {
                        key: "Manufacturer".into(),
                        value: "Acme".into(),
                    },
                    pcbcraft_doc::ComponentField {
                        key: "MPN".into(),
                        value: "AC-10K-0603".into(),
                    },
                    pcbcraft_doc::ComponentField {
                        key: "Distributor PN".into(),
                        value: "DIST-1".into(),
                    },
                ],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        project.variants.push(pcbcraft_doc::Variant {
            name: "Build A".into(),
            note: None,
            dnp: vec![5],
            omitted_parts: Default::default(),
            footprints: vec![],
        });
        project.validate()?;

        let artifact = bom_rows(&project, &[], Some("Build A"))?;
        assert_eq!(
            artifact.lines.len(),
            1,
            "the four identical resistors group to one line"
        );
        assert_eq!(artifact.lines[0].quantity, 4);
        assert_eq!(bom_reference_ranges(&artifact.lines[0].references), "R1-R4");
        assert_eq!(artifact.lines[0].manufacturer, "Acme");
        assert_eq!(artifact.lines[0].mpn, "AC-10K-0603");
        assert_eq!(
            artifact.dnp_lines[0].distributor_pns,
            vec!["DIST-1".to_string()]
        );
        assert_eq!(
            artifact.part_count, 4,
            "the summary counts the assembled build only"
        );
        assert_eq!(
            artifact.dnp_lines.len(),
            1,
            "the DNP resistor is listed under DNP"
        );
        assert_eq!(
            bom_reference_ranges(&artifact.dnp_lines[0].references),
            "R5"
        );

        let csv = bom_artifact_csv(&project, &[], Some("Build A"), BomDnp::List)?;
        assert!(csv.contains("R1-R4"));
        assert!(csv.contains("AC-10K-0603"));
        assert!(csv.contains("DIST-1"));
        assert!(csv.contains("DNP"));
        assert!(csv.contains("R5"));
        assert!(csv.contains("# 1 lines, 4 parts"));

        let csv_off = bom_artifact_csv(&project, &[], Some("Build A"), BomDnp::Exclude)?;
        assert!(!csv_off.contains("R5"));
        assert!(!csv_off.contains("DNP"));

        Ok(())
    }

    #[test]
    fn bom_xlsx_workbook_holds_the_same_rows_as_the_csv() -> Result<(), String> {
        let mut project = Project::default();
        for (id, reference) in [(1, "R1"), (2, "R2"), (3, "R3"), (4, "R4"), (5, "R5")] {
            project.components.push(pcbcraft_doc::Component {
                sourcing: Default::default(),
                sheet: 0,
                instance: None,
                prototype: None,
                id,
                reference: reference.into(),
                value: "10k".into(),
                kind: "resistor".into(),
                position: Point::new(10.0, 10.0),
                rotation: 0.0,
                pins: vec![
                    pcbcraft_doc::Pin {
                        number: "1".into(),
                        offset: Point::new(-1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        appearances: vec![],
                        name: String::new(),
                        unit: 1,
                    },
                    pcbcraft_doc::Pin {
                        number: "2".into(),
                        name: String::new(),
                        offset: Point::new(1.0, 0.0),
                        net: None,
                        electrical_type: "passive".into(),
                        direction: None,
                        unit: 1,
                        appearances: vec![],
                    },
                ],
                units: vec![],
                library_symbol: None,
                library_footprint: None,
                fields: vec![
                    pcbcraft_doc::ComponentField {
                        key: "Manufacturer".into(),
                        value: "Acme".into(),
                    },
                    pcbcraft_doc::ComponentField {
                        key: "MPN".into(),
                        value: "AC-10K-0603".into(),
                    },
                    pcbcraft_doc::ComponentField {
                        key: "Distributor PN".into(),
                        value: "DIST-1".into(),
                    },
                ],
                compliance: Default::default(),
                include_in_bom: true,
                include_in_placement: true,
                part: None,
            });
        }
        project.variants.push(pcbcraft_doc::Variant {
            name: "Build A".into(),
            note: None,
            dnp: vec![5],
            omitted_parts: Default::default(),
            footprints: vec![],
        });
        project.validate()?;

        let xlsx = bom_xlsx(&project, &[], Some("Build A"), BomDnp::List)?;
        assert!(xlsx.starts_with(b"PK"), "the workbook is a zip");
        let text = String::from_utf8_lossy(&xlsx).into_owned();
        assert!(
            text.contains("[Content_Types].xml"),
            "the workbook declares its parts"
        );
        assert!(
            text.contains("xl/worksheets/sheet1.xml"),
            "the workbook names its one sheet"
        );
        assert!(
            text.contains("Bill of Materials"),
            "the sheet is named for the bill"
        );
        assert!(text.contains("<b/>"), "the header style is bold");
        for needle in [
            "Designator",
            "Quantity",
            "Value",
            "Footprint",
            "Manufacturer",
            "MPN",
            "Distributor PN",
            "R1-R4",
            "10k",
            "AC-10K-0603",
            "DIST-1",
            "R5",
            "# 1 lines, 4 parts",
        ] {
            assert!(
                text.contains(needle),
                "the sheet carries {needle} from the csv"
            );
        }

        Ok(())
    }
}

/// Helpers shared by the unit tests of several modules.
#[cfg(test)]
pub(crate) mod test_support {
    use pcbcraft_doc::{LibraryFootprint, Pin, Project};
    use pcbcraft_library::{FootprintDefinition, FootprintPad};

    /// Give every component that owns a placed footprint the embedded footprint
    /// definition and the pins that the footprint's pads imply, so a hand built
    /// board validates: one pin per pad number, on the pad's net, and the
    /// pads' geometry in the embedded definition.
    pub(crate) fn embed_pad_geometry(project: &mut Project) {
        for f in &project.board.footprints {
            let pads: Vec<FootprintPad> = f
                .pads
                .iter()
                .filter_map(|pad| pad.geometry.clone())
                .collect();
            if pads.is_empty() || pads.len() != f.pads.len() {
                continue;
            }
            let Some(c) = project.components.iter_mut().find(|c| c.id == f.component) else {
                continue;
            };
            if c.library_footprint.is_none() {
                c.library_footprint = Some(LibraryFootprint {
                    library: "Test".into(),
                    definition: FootprintDefinition {
                        name: "T".into(),
                        pads,
                        ..Default::default()
                    },
                });
            }
            c.pins = f
                .pads
                .iter()
                .map(|pad| Pin {
                    number: pad.number.clone(),
                    net: pad.net,
                    ..Pin::default()
                })
                .collect();
        }
    }
}

#[test]
fn idf_library_includes_3d_model_reference_when_present() -> Result<(), String> {
    let mut project = Project::default();
    project.board.width = 60.0;
    project.board.height = 40.0;
    let geometry = |number: &str, x: f64| pcbcraft_library::FootprintPad {
        number: number.into(),
        pad_type: "smd".into(),
        shape: "rect".into(),
        position: Point::new(x, 0.0),
        rotation: 0.0,
        size: Point::new(1.0, 1.0),
        layers: vec!["F.Cu".into()],
        drill: None,
        roundrect_ratio: None,
        raw_source: String::new(),
        chamfer: None,
        polygon: Vec::new(),
    };
    project.components.push(pcbcraft_doc::Component {
        sheet: 0,
        id: 1,
        reference: "U1".into(),
        value: "IC".into(),
        kind: "ic".into(),
        position: Point::new(10.0, 10.0),
        rotation: 0.0,
        pins: vec![pcbcraft_doc::Pin {
            number: "1".into(),
            name: String::new(),
            offset: Point::new(-1.0, 0.0),
            net: None,
            electrical_type: "input".into(),
            direction: None,
            unit: 1,
            appearances: Default::default(),
        }],
        units: vec![],
        library_symbol: None,
        library_footprint: Some(pcbcraft_doc::LibraryFootprint {
            library: "Test".into(),
            definition: pcbcraft_library::FootprintDefinition {
                name: "QFN20".into(),
                description: String::new(),
                keywords: String::new(),
                pads: vec![geometry("1", -1.0)],
                graphics: vec![],
                model: Some(pcbcraft_library::Model3D {
                    path: "models/qfn20.step".into(),
                    offset: [0.0, 0.0, 0.0],
                    scale: [1.0, 1.0, 1.0],
                    rotate: [0.0, 0.0, 0.0],
                    embedded: String::new(),
                    cad_part: None,
                    body_id: None,
                    raw_source: String::new(),
                }),
                rules: None,
                raw_source: String::new(),
                unsupported: vec![],
                box_body: Default::default(),
                source: None,
                retained: Default::default(),
            },
        }),
        fields: vec![],
        compliance: Default::default(),
        include_in_bom: true,
        include_in_placement: true,
        instance: Default::default(),
        part: None,
        prototype: Default::default(),
        sourcing: Default::default(),
    });
    project.board.footprints.push(pcbcraft_doc::Footprint {
        id: 10,
        component: 1,
        position: Point::new(20.0, 20.0),
        rotation: 0.0,
        locked: None,
        side: None,
        pads: vec![pcbcraft_doc::Pad {
            number: "1".into(),
            offset: Point::new(-1.0, 0.0),
            diameter: 1.0,
            net: None,
            castellated: None,
            geometry: Some(geometry("1", -1.0)),
        }],
        preserved: Default::default(),
    });
    project.validate()?;
    let library = idf_library(&project)?;
    assert!(
        library.contains(".3D\n"),
        "the library includes a 3D section when a model is present"
    );
    assert!(
        library.contains("QFN20 Test/QFN20 STEP models/qfn20.step"),
        "the 3D section references the model file"
    );
    assert!(
        library.contains(".END_3D\n"),
        "the 3D section is properly closed"
    );
    Ok(())
}
