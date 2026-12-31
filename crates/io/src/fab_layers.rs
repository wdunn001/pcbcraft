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
        || (!layers.is_empty() && !layers.iter().any(|l| l.starts_with("F.")));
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

/// Relative path under `features/` for one copper layer tree.
pub fn odb_features_key(p: &Project, layer: Layer) -> String {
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
}
