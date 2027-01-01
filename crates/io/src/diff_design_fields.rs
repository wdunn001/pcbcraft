//! Registry of [`Project`] and [`Board`] fields used by design diff and its field audit.
//!
//! Each field is declared once; the macro emits exhaustive destructuring for compile-time
//! coverage and a tagged field list for the audit test.
use pcbcraft_doc::{Board, Project};

/// How the design diff treats one field.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub(crate) enum FieldClass {
    Compared,
    Excluded(&'static str),
    /// Compared field by field through its own list.
    Nested,
}

#[cfg(test)]
macro_rules! field_class {
    (compared) => {
        FieldClass::Compared
    };
    (excluded, $reason:literal) => {
        FieldClass::Excluded($reason)
    };
    (nested) => {
        FieldClass::Nested
    };
}

macro_rules! design_diff_fields {
    (
        struct $struct:ident, touch $touch:ident, list $list:ident {
            $($field:ident : $kind:ident $(($reason:literal))?),* $(,)?
        }
    ) => {
        pub(crate) fn $touch(value: &$struct) {
            let $struct { $($field),* } = value;
            let _ = ($($field),*);
        }

        #[cfg(test)]
        pub(crate) const $list: &[(&str, FieldClass)] = &[
            $((stringify!($field), field_class!($kind $(, $reason)?))),*
        ];
    };
}

design_diff_fields! {
    struct Project, touch project_diff_touch_fields, list PROJECT_FIELDS {
        format: excluded ("file format marker, not schematic or board geometry"),
        version: excluded ("file format version number, not editable design content"),
        layer_naming: excluded ("stackup naming marker on save, not a design setting"),
        name: compared,
        unit: compared,
        components: compared,
        nets: compared,
        net_classes: compared,
        class_pairs: compared,
        sheets: compared,
        root_sheet_name: compared,
        page_settings: compared,
        ports: compared,
        schematic_pages: compared,
        sheet_instances: compared,
        bom_fields: compared,
        manufacturers: compared,
        compliance_settings: compared,
        compliance_mutes: compared,
        export_trade: compared,
        drawing_frame: compared,
        files: compared,
        reference_images: compared,
        variants: compared,
        graphic_groups: compared,
        object_groups: compared,
        locked_objects: compared,
        output_jobs: compared,
        artifacts: compared,
        packages: compared,
        package_runs: compared,
        panel: compared,
        custom_checks: compared,
        assumptions: compared,
        programming_recovery: compared,
        probes: compared,
        pin_matrix: compared,
        reroute_parts: compared,
        meta: compared,
        decoupling: compared,
        eye_diagram: compared,
        parameters: compared,
        bindings: compared,
        constraints: compared,
        esd_max_distance_mm: compared,
        stitch_distance_mm: compared,
        testpoint_ground_distance_mm: compared,
        crosstalk_gap_widths: compared,
        crosstalk_edge_fraction: compared,
        rule_severity: compared,
        rule_exclusions: compared,
        rule_regions: compared,
        companion_rules: compared,
        part_links: compared,
        library_table: compared,
        padstacks: compared,
        machine_profiles: compared,
        wires: compared,
        drawn_wires: compared,
        graphics: compared,
        labels: compared,
        no_connects: compared,
        board: nested,
        library: compared,
        auto_sync: compared,
        board_only: compared,
        collab_seq: excluded ("collaboration sequence metadata, not design geometry"),
    }
}

design_diff_fields! {
    struct Board, touch board_diff_touch_fields, list BOARD_FIELDS {
        width: compared,
        height: compared,
        thickness: compared,
        clearance: compared,
        track_width: compared,
        rules: compared,
        layer_connection: compared,
        finish: compared,
        er: compared,
        drill_origin: compared,
        via_covering_default: compared,
        layer_records: compared,
        copper_layer_roles: compared,
        via_spans: compared,
        machining: compared,
        conformal_coat_keepout: compared,
        pair_rules: compared,
        diff_pairs: compared,
        length_groups: compared,
        rule_areas: compared,
        outline: compared,
        outline_arcs: compared,
        layer_shapes: compared,
        footprints: compared,
        tracks: compared,
        vias: compared,
        fiducials: compared,
        netties: compared,
        holes: compared,
        datums: compared,
        enclosure: compared,
        user_layers: compared,
        zones: compared,
        cutouts: compared,
        texts: compared,
        preserved: excluded ("verbatim import subtrees kept for export round-trip"),
    }
}
