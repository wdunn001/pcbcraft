//! Shared copper layer names and routing for fabrication exports.
//! # Rules
//! - Physical order: index 0 is top, the last index is bottom.
//! - Gerber X2 file functions and ODB matrix type tokens carry plane or signal tags on inner layers when the stack records them.
//! # Dependencies
//! - crates/doc/src/lib.rs (`Project`, `Layer`, `LayerRecord`)
//! # Do not
//! - Mirror inner copper coordinates; only the bottom layer mirrors like today's back copper.
use pcbcraft_doc::{Footprint, Layer, Project};

/// True when coordinates for this copper layer should be mirrored for film polarity.
pub fn copper_mirror_for_fabrication(p: &Project, layer: Layer) -> bool {
    layer.index() + 1 == p.copper_layer_count()
}

/// Gerber X2 `%TF.FileFunction,...` value for one copper layer.
pub fn copper_gerber_file_function(p: &Project, layer: Layer) -> String {
    let position = layer.index() as u32 + 1;
    let count = p.copper_layer_count();
    if layer.index() == 0 {
        return format!("Copper,L{position},Top");
    }
    if layer.index() + 1 == count {
        return format!("Copper,L{position},Bot");
    }
    let name = p.layer_name(layer);
    let role = p
        .copper_layer_records()
        .find(|r| r.name == name)
        .and_then(|r| r.copper_role.as_deref())
        .unwrap_or("signal");
    let tag = match role {
        "plane" => "Plane",
        "mixed" => "Mixed",
        "hatched" => "Hatched",
        _ => "Signal",
    };
    format!("Copper,L{position},Inr,{tag}")
}

/// Plain-English copper label for stackup and IPC (Top, Inner 1, Inner 2, Bottom).
pub fn copper_fabrication_label(p: &Project, layer: Layer) -> String {
    let count = p.copper_layer_count();
    if layer.index() == 0 {
        "Top".into()
    } else if layer.index() + 1 == count {
        "Bottom".into()
    } else {
        format!("Inner {}", layer.index())
    }
}

/// Whether a pad should appear on the given copper layer in fabrication plots.
pub fn pad_on_copper_layer(
    p: &Project,
    f: &Footprint,
    pad: &pcbcraft_doc::Pad,
    layer: Layer,
) -> bool {
    if let Some(g) = pad.geometry.as_ref() {
        if g.pad_type == "unplated" {
            return false;
        }
        let through = g.pad_type == "thru_hole" || g.drill.is_some();
        if through {
            return true;
        }
    }
    let bottom_index = p.copper_layer_count().saturating_sub(1);
    let layers = f.pad_geometry_layers(pad);
    let on_back = f.board_side() == Layer::Back
        || (!layers.is_empty()
            && !layers
                .iter()
                .any(|l| l.starts_with("F.") || l == "*.Cu" || l == "F&B.Cu"));
    if layer.index() == 0 {
        !on_back
    } else if layer.index() == bottom_index {
        on_back
    } else {
        false
    }
}

/// Excellon attribute line for through-hole plating spanning the whole stack.
pub fn through_plating_line(p: &Project) -> String {
    let bottom = p.copper_layer_count();
    format!("Plated,1,{bottom},PTH")
}

/// Excellon attribute line for unplated holes through the whole stack.
pub fn npth_plating_line(p: &Project) -> String {
    let bottom = p.copper_layer_count();
    format!("NonPlated,1,{bottom},NPTH")
}

/// ODB++ matrix layer type token: GTL top, GBL bottom, GP inner plane, SG inner signal.
pub fn odb_layer_suffix(p: &Project, layer: Layer) -> &'static str {
    if layer.index() == 0 {
        return "GTL";
    }
    if layer.index() + 1 == p.copper_layer_count() {
        return "GBL";
    }
    if p.copper_layer_is_plane(layer) {
        return "GP";
    }
    let name = p.layer_name(layer);
    let role = p
        .copper_layer_records()
        .find(|r| r.name == name)
        .and_then(|r| r.copper_role.as_deref())
        .unwrap_or("signal");
    match role {
        "plane" => "GP",
        "mixed" => "MX",
        _ => "SG",
    }
}

/// ODB++ board outline and cutouts live under `features/misc`; copper trees must not.
const ODB_RESERVED_FEATURES_KEY: &str = "misc";

/// Normalised layer label before collision checks (two-layer boards use fixed names).
fn odb_features_key_stem(p: &Project, layer: Layer) -> String {
    if p.copper_layer_count() <= 2 && layer.index() == 0 {
        "top".into()
    } else if p.copper_layer_count() <= 2 && layer.index() == 1 {
        "bottom".into()
    } else {
        odb_features_key_from_layer_name(&p.layer_name(layer))
    }
}

fn odb_features_key_from_layer_name(name: &str) -> String {
    let normalized = name.replace(['.', '/', '\\'], "_");
    normalized
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("_")
        .to_ascii_lowercase()
}

/// Relative path under `features/` for one copper layer tree.
///
/// Keys are unique in stack order. A reserved `misc` stem or a duplicate normalised
/// stem gets a `_lN` suffix first (`N` is the 1-based copper index). If that key is
/// already taken, including by another layer whose name matches a generated suffix,
/// `N` increments until the key is free.
pub fn odb_features_key(p: &Project, layer: Layer) -> String {
    let layers = p.copper_layers();
    let target = layer.index();
    let mut stems_seen = std::collections::HashSet::new();
    let mut keys_seen = std::collections::HashSet::new();
    for (i, &copper) in layers.iter().enumerate() {
        let row = i + 1;
        let stem = odb_features_key_stem(p, copper);
        let stem_needs_suffix = stem == ODB_RESERVED_FEATURES_KEY || stems_seen.contains(&stem);
        stems_seen.insert(stem.clone());
        let mut key = if stem_needs_suffix {
            format!("{stem}_l{row}")
        } else {
            stem.clone()
        };
        let mut suffix = row;
        while key == ODB_RESERVED_FEATURES_KEY || keys_seen.contains(&key) {
            key = format!("{stem}_l{suffix}");
            suffix += 1;
        }
        keys_seen.insert(key.clone());
        if copper.index() == target {
            return key;
        }
    }
    odb_features_key_stem(p, layer)
}

/// Refuses ODB export when two copper names rewrite to one features stem.
///
/// Case-only duplicates are left to [`odb_features_key`], which adds a `_lN` suffix.
pub fn ensure_odb_features_stems_distinct(p: &Project) -> Result<(), String> {
    let mut stem_to_names: std::collections::BTreeMap<String, Vec<String>> =
        std::collections::BTreeMap::new();
    for layer in p.copper_layers() {
        let name = p.layer_name(layer).to_string();
        let stem = odb_features_key_stem(p, layer);
        stem_to_names.entry(stem).or_default().push(name);
    }
    for (stem, names) in stem_to_names {
        if names.len() < 2 {
            continue;
        }
        let canonical = names[0].to_ascii_lowercase();
        if names
            .iter()
            .all(|name| name.to_ascii_lowercase() == canonical)
        {
            continue;
        }
        let quoted: Vec<String> = names.iter().map(|name| format!("{name:?}")).collect();
        return Err(format!(
            "ODB export refuses copper layers {} that share features key {stem} after rewrite",
            quoted.join(" and ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use pcbcraft_doc::Pad;
    use pcbcraft_geom::Point;
    use pcbcraft_library::FootprintPad;

    fn smd_pad_authored_on_top() -> Pad {
        Pad {
            number: "1".into(),
            offset: Point::new(0.0, 0.0),
            diameter: 1.0,
            net: None,
            castellated: None,
            geometry: Some(FootprintPad {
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
        }
    }

    #[test]
    fn odb_matrix_suffix_marks_inner_plane_and_signal_from_copper_role() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                copper_role: Some("plane".into()),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In2.Cu".into(),
                kind: "copper".into(),
                copper_role: None,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
        ];
        project.validate()?;
        assert_eq!(odb_layer_suffix(&project, Layer::from_index(0)?), "GTL");
        assert_eq!(odb_layer_suffix(&project, Layer::from_index(1)?), "GP");
        assert_eq!(odb_layer_suffix(&project, Layer::from_index(2)?), "SG");
        assert_eq!(odb_layer_suffix(&project, Layer::from_index(3)?), "GBL");
        Ok(())
    }

    #[test]
    fn odb_layer_suffix_uses_gp_when_plane_role_comes_from_board_command() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                copper_role: Some("signal".into()),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
        ];
        let inner = Layer::from_index(1)?;
        project.set_copper_layer_plane_role(inner, "ground")?;
        project.validate()?;
        assert_eq!(odb_layer_suffix(&project, inner), "GP");
        Ok(())
    }

    #[test]
    fn odb_features_key_slash_becomes_single_path_segment() -> Result<(), String> {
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
        project.validate()?;
        let key = odb_features_key(&project, Layer::from_index(1)?);
        assert!(
            !key.contains('/') && !key.contains('\\'),
            "slash must not reach the features path: {key}"
        );
        assert_eq!(key, "gnd_pwr");
        Ok(())
    }

    #[test]
    fn odb_features_key_backslash_becomes_single_path_segment() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: r"PWR\GND".into(),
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
        let key = odb_features_key(&project, Layer::from_index(1)?);
        assert_eq!(key, "pwr_gnd");
        Ok(())
    }

    #[test]
    fn odb_features_key_matrix_and_feature_file_use_same_key_after_rewrite() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "Sig/Pwr".into(),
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
        let layer = Layer::from_index(1)?;
        let key = odb_features_key(&project, layer);
        assert_eq!(key, "sig_pwr");
        assert_eq!(
            key,
            odb_features_key_from_layer_name(&project.layer_name(layer))
        );
        Ok(())
    }

    #[test]
    fn odb_features_key_collapses_whitespace_for_matrix_and_feature_paths() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "Inner GND".into(),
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
        assert_eq!(
            odb_features_key(&project, Layer::from_index(1)?),
            "inner_gnd"
        );
        Ok(())
    }

    #[test]
    fn back_mounted_surface_pad_plots_on_bottom_copper_only() -> Result<(), String> {
        let project = Project::default();
        let footprint = Footprint {
            id: 1,
            component: 1,
            position: Point::new(0.0, 0.0),
            rotation: 0.0,
            locked: None,
            pads: vec![smd_pad_authored_on_top()],
            preserved: Default::default(),
            side: Some(Layer::Back),
        };
        let pad = &footprint.pads[0];
        let top = Layer::from_index(0)?;
        let bottom = Layer::from_index(1)?;
        assert!(
            !pad_on_copper_layer(&project, &footprint, pad, top),
            "top copper must not carry a back-side surface pad"
        );
        assert!(
            pad_on_copper_layer(&project, &footprint, pad, bottom),
            "bottom copper must carry the back-side surface pad"
        );
        Ok(())
    }

    #[test]
    fn pad_without_geometry_follows_footprint_side() -> Result<(), String> {
        let project = Project::default();
        let pad = Pad {
            number: "1".into(),
            offset: Point::new(0.0, 0.0),
            diameter: 0.8,
            net: None,
            castellated: None,
            geometry: None,
        };
        let top_footprint = Footprint {
            id: 1,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            pads: vec![pad.clone()],
            preserved: Default::default(),
            side: None,
        };
        let bottom_footprint = Footprint {
            side: Some(Layer::Back),
            id: 2,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            pads: vec![pad],
            preserved: Default::default(),
        };
        let top = Layer::from_index(0)?;
        let bottom = Layer::from_index(1)?;
        assert!(pad_on_copper_layer(
            &project,
            &top_footprint,
            &top_footprint.pads[0],
            top
        ));
        assert!(!pad_on_copper_layer(
            &project,
            &top_footprint,
            &top_footprint.pads[0],
            bottom
        ));
        assert!(!pad_on_copper_layer(
            &project,
            &bottom_footprint,
            &bottom_footprint.pads[0],
            top
        ));
        assert!(pad_on_copper_layer(
            &project,
            &bottom_footprint,
            &bottom_footprint.pads[0],
            bottom
        ));
        Ok(())
    }

    #[test]
    fn surface_pad_on_all_copper_layers_follows_part_side() -> Result<(), String> {
        let project = Project::default();
        let all_cu_smd = Pad {
            number: "1".into(),
            offset: Point::new(0.0, 0.0),
            diameter: 0.8,
            net: None,
            castellated: None,
            geometry: Some(FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: Point::new(0.0, 0.0),
                rotation: 0.0,
                size: Point::new(1.0, 0.6),
                layers: vec!["*.Cu".into()],
                drill: None,
                roundrect_ratio: None,
                chamfer: None,
                polygon: vec![],
                raw_source: String::new(),
            }),
        };
        let top_footprint = Footprint {
            id: 1,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            pads: vec![all_cu_smd.clone()],
            preserved: Default::default(),
            side: None,
        };
        let bottom_footprint = Footprint {
            id: 2,
            component: 1,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            pads: vec![all_cu_smd],
            preserved: Default::default(),
            side: Some(Layer::Back),
        };
        let top = Layer::from_index(0)?;
        let bottom = Layer::from_index(1)?;
        assert!(
            pad_on_copper_layer(&project, &top_footprint, &top_footprint.pads[0], top),
            "top-side surface pad on *.Cu must land on top copper"
        );
        assert!(
            !pad_on_copper_layer(&project, &top_footprint, &top_footprint.pads[0], bottom),
            "top-side surface pad on *.Cu must not land on bottom copper"
        );
        assert!(
            !pad_on_copper_layer(&project, &bottom_footprint, &bottom_footprint.pads[0], top),
            "bottom-side surface pad on *.Cu must not land on top copper"
        );
        assert!(
            pad_on_copper_layer(
                &project,
                &bottom_footprint,
                &bottom_footprint.pads[0],
                bottom
            ),
            "bottom-side surface pad on *.Cu must land on bottom copper"
        );
        Ok(())
    }

    fn four_layer_test_stack() -> Vec<pcbcraft_doc::LayerRecord> {
        vec![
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
        ]
    }

    #[test]
    fn ensure_odb_features_stems_distinct_refuses_rewrite_collisions() -> Result<(), String> {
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
        let err = ensure_odb_features_stems_distinct(&project)
            .err()
            .ok_or("rewrite collision must be refused")?;
        assert!(
            err.contains("a b") || err.contains("a/b"),
            "refusal must name the layer: {err}"
        );
        Ok(())
    }

    #[test]
    fn ensure_odb_features_stems_distinct_allows_case_only_collisions() -> Result<(), String> {
        let mut project = Project::default();
        let mut stack = four_layer_test_stack();
        stack[1].name = "in1.cu".into();
        stack[2].name = "In1.Cu".into();
        project.board.layer_records = stack;
        project.validate()?;
        ensure_odb_features_stems_distinct(&project)?;
        Ok(())
    }

    #[test]
    fn odb_features_keys_are_unique_for_every_copper_layer() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = four_layer_test_stack();
        project.validate()?;
        let mut keys = std::collections::HashSet::new();
        for layer in project.copper_layers() {
            let key = odb_features_key(&project, layer);
            if !keys.insert(key.clone()) {
                return Err(format!("duplicate ODB features key {key}"));
            }
            if key == ODB_RESERVED_FEATURES_KEY {
                return Err("copper features key must not be misc".into());
            }
        }
        Ok(())
    }

    #[test]
    fn odb_features_keys_disambiguate_colliding_normalised_names() -> Result<(), String> {
        let mut project = Project::default();
        let mut stack = four_layer_test_stack();
        stack[1].name = "in1.cu".into();
        stack[2].name = "In1.Cu".into();
        project.board.layer_records = stack;
        project.validate()?;
        let inner_first = odb_features_key(&project, Layer::from_index(1)?);
        let inner_second = odb_features_key(&project, Layer::from_index(2)?);
        if inner_first == inner_second {
            return Err("colliding layer names must not share one features key".into());
        }
        assert_eq!(inner_first, "in1_cu");
        assert_eq!(inner_second, "in1_cu_l3");
        Ok(())
    }

    #[test]
    fn odb_features_key_avoids_the_reserved_misc_path() -> Result<(), String> {
        let mut project = Project::default();
        let mut stack = four_layer_test_stack();
        stack[1].name = "misc".into();
        project.board.layer_records = stack;
        project.validate()?;
        let key = odb_features_key(&project, Layer::from_index(1)?);
        if key == ODB_RESERVED_FEATURES_KEY {
            return Err("a copper layer named misc must not use the misc features path".into());
        }
        assert_eq!(key, "misc_l2");
        Ok(())
    }

    #[test]
    fn odb_features_keys_when_a_layer_name_matches_a_generated_suffix() -> Result<(), String> {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "F.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "in1.cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In1.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "in1_cu_l3".into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            },
        ];
        project.validate()?;
        let mut keys = std::collections::HashSet::new();
        for layer in project.copper_layers() {
            let key = odb_features_key(&project, layer);
            if !keys.insert(key.clone()) {
                return Err(format!("duplicate ODB features key {key}"));
            }
        }
        assert_eq!(
            odb_features_key(&project, Layer::from_index(2)?),
            "in1_cu_l3"
        );
        assert_eq!(
            odb_features_key(&project, Layer::from_index(3)?),
            "in1_cu_l3_l4"
        );
        Ok(())
    }

    #[test]
    fn odb_features_keys_when_misc_suffixed_name_collides_with_reserved_remap() -> Result<(), String>
    {
        let mut project = Project::default();
        project.board.layer_records = vec![
            pcbcraft_doc::LayerRecord {
                name: "misc".into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "misc_l1".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "In2.Cu".into(),
                kind: "copper".into(),
                thickness: 0.0175,
                ..Default::default()
            },
            pcbcraft_doc::LayerRecord {
                name: "B.Cu".into(),
                kind: "copper".into(),
                thickness: 0.035,
                ..Default::default()
            },
        ];
        project.validate()?;
        assert_eq!(odb_features_key(&project, Layer::from_index(0)?), "misc_l1");
        assert_eq!(
            odb_features_key(&project, Layer::from_index(1)?),
            "misc_l1_l2"
        );
        let mut keys = std::collections::HashSet::new();
        for layer in project.copper_layers() {
            keys.insert(odb_features_key(&project, layer));
        }
        if keys.len() != project.copper_layer_count() as usize {
            return Err("every copper layer must have a distinct features key".into());
        }
        Ok(())
    }
}
