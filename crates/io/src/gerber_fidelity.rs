//! Gerber X2 aperture and file functions for fabrication fidelity (issue #336).
use pcbcraft_doc::{CopperZone, Footprint, Layer, Pad, Project, ViaCovering, ZoneConnect};
use pcbcraft_geom::{Point, point_in_polygon};
use std::collections::BTreeMap;

/// MD5 hex digest of `body`, lowercase, for `%TF.MD5`.
pub(crate) fn gerber_md5_hex(body: &str) -> String {
    format!("{:x}", md5::compute(body.as_bytes()))
}

/// Insert `%TF.MD5` before `M02*`; the hash covers the file without that attribute.
pub(crate) fn attach_gerber_md5(text: String) -> String {
    let marker = "M02*\n";
    let Some(prefix) = text.strip_suffix(marker) else {
        return text;
    };
    let hash = gerber_md5_hex(prefix);
    format!("{prefix}%TF.MD5,{hash}*%\n{marker}")
}

/// Like [`attach_gerber_md5`], but the attribute goes in the header, just before
/// the format block, with the other X2 file attributes. The digest is the same:
/// the file without the attribute and without the closing `M02*`.
pub(crate) fn attach_gerber_md5_in_header(text: String) -> String {
    let marker = "M02*\n";
    let Some(prefix) = text.strip_suffix(marker) else {
        return text;
    };
    let Some(at) = prefix.find("%FSLAX") else {
        return attach_gerber_md5(text);
    };
    let hash = gerber_md5_hex(prefix);
    format!(
        "{}%TF.MD5,{hash}*%\n{}{marker}",
        &prefix[..at],
        &prefix[at..]
    )
}

/// Check `%TF.MD5` against the file body (reader acceptance for issue #336).
pub fn verify_gerber_md5(text: &str) -> Result<(), String> {
    let marker = "M02*\n";
    let Some(full) = text.strip_suffix(marker) else {
        return Err("gerber file does not end with M02".into());
    };
    let md5_line = full
        .lines()
        .rev()
        .find(|line| line.contains("TF.MD5,"))
        .ok_or("gerber file has no MD5 attribute")?;
    let stated = md5_line
        .trim()
        .trim_start_matches('%')
        .strip_prefix("TF.MD5,")
        .and_then(|rest| rest.strip_suffix("*%"))
        .ok_or("gerber MD5 attribute is malformed")?;
    let body = full
        .lines()
        .filter(|line| !line.contains("TF.MD5,"))
        .collect::<Vec<_>>()
        .join("\n");
    let body = format!("{body}\n");
    let expected = gerber_md5_hex(&body);
    if stated != expected {
        return Err("gerber MD5 does not match the file body".into());
    }
    Ok(())
}

/// True when the pad's mask layer defines copper (mask present, no explicit copper layer).
pub(crate) fn pad_mask_defined(fp: &Footprint, pad: &Pad) -> bool {
    let Some(g) = pad.geometry.as_ref() else {
        return false;
    };
    if g.pad_type != "smd" {
        return false;
    }
    let layers = fp.pad_geometry_layers(pad);
    let mask = layers.iter().any(|l| l.ends_with(".Mask") || l == "*.Mask");
    let copper = layers
        .iter()
        .any(|l| l.ends_with(".Cu") || l == "*.Cu" || l == "F&B.Cu");
    mask && !copper
}

pub(crate) fn smd_aperture_function(fp: &Footprint, pad: &Pad) -> &'static str {
    if pad_mask_defined(fp, pad) {
        "SMDPad,SMDef"
    } else {
        "SMDPad,CuDef"
    }
}

pub(crate) fn pad_is_through(pad: &Pad) -> bool {
    pad.geometry.as_ref().is_some_and(|g| {
        g.pad_type == "thru_hole" || g.drill.is_some() || g.layers.iter().any(|l| l == "*.Cu")
    })
}

pub(crate) fn copper_layer_is_back(p: &Project, layer: Layer) -> bool {
    layer.index() + 1 == p.copper_layer_count()
}

pub(crate) fn pad_copper_aperture_function(
    p: &Project,
    layer: Layer,
    fp: &Footprint,
    pad: &Pad,
) -> Option<&'static str> {
    if !fp.pad_on_copper(pad, layer) {
        return None;
    }
    let outer = layer.index() == 0 || copper_layer_is_back(p, layer);
    if pad_mask_defined(fp, pad) {
        return Some(smd_aperture_function(fp, pad));
    }
    if pad_is_through(pad) {
        if outer {
            return None;
        }
        return Some("ComponentPad");
    }
    if pad
        .geometry
        .as_ref()
        .is_some_and(|g| g.pad_type == "smd" || g.drill.is_none())
    {
        return Some(smd_aperture_function(fp, pad));
    }
    None
}

/// True when the stackup records that the layer carries plane or pour copper.
fn layer_records_pours(p: &Project, layer: Layer) -> bool {
    p.copper_layer_is_plane(layer)
        || p.copper_layer_records()
            .nth(usize::from(layer.index()))
            .and_then(|r| r.copper_role.as_deref())
            .is_some_and(|role| matches!(role, "plane" | "mixed" | "hatched"))
}

/// Antipad and thermal relief discs for the pads and vias inside one poured zone.
///
/// # Rules
/// - A disc spans the gap the pour already leaves open. The caller writes it in
///   clear polarity before any pour, so it names the gap and changes no copper.
/// - Only layers recorded as plane, mixed or hatched copper get discs.
///
/// # Dependencies
/// - crates/doc/src/fill.rs (`zone_fill` cuts the clearances and relief gaps)
pub(crate) fn plane_pour_aperture_flashes(
    p: &Project,
    zone: &CopperZone,
) -> Result<Vec<(Point, f64, &'static str)>, String> {
    if !layer_records_pours(p, zone.layer) {
        return Ok(Vec::new());
    }
    let settings = zone.pour_settings();
    let inside = |at: Point| {
        point_in_polygon(at, &zone.outline)
            && !zone.cutouts.iter().any(|cut| point_in_polygon(at, cut))
    };
    let mut out = Vec::new();
    for v in &p.board.vias {
        if !inside(v.position) || !p.via_span_layers(v).contains(&zone.layer) {
            continue;
        }
        if v.net == zone.net {
            if settings.via_connect == ZoneConnect::Relief {
                let d = v.diameter + 2.0 * settings.relief_gap;
                out.push((v.position, d, "ThermalReliefPad"));
            }
            continue;
        }
        let clearance = p.required_clearance_at(
            zone.net, v.net, v.position, v.position, zone.layer, zone.layer,
        );
        let d = (v.diameter + 2.0 * clearance).max(0.001);
        out.push((v.position, d, "AntiPad"));
    }
    for f in &p.board.footprints {
        for pad in &f.pads {
            if !f.pad_on_copper(pad, zone.layer) {
                continue;
            }
            let at = f.pad_world_position(pad);
            if !inside(at) {
                continue;
            }
            let outline = pad.outline_points();
            let mut max_r = 0.0f64;
            for pt in &outline {
                let d = at.distance(f.place(*pt));
                max_r = max_r.max(d);
            }
            let net = pad.net.unwrap_or(0);
            if net == zone.net {
                if settings.pad_connect == ZoneConnect::Relief {
                    let d = (max_r * 2.0 + 2.0 * settings.relief_gap).max(0.001);
                    out.push((at, d, "ThermalReliefPad"));
                }
                continue;
            }
            let clearance = p.required_clearance_at(zone.net, net, at, at, zone.layer, zone.layer);
            let d = (max_r * 2.0 + 2.0 * clearance).max(0.001);
            out.push((at, d, "AntiPad"));
        }
    }
    Ok(out)
}

/// Gerber file function for a mask-family stack row and its outward index (1 is next to the board).
pub(crate) fn mask_row_file_function(kind: &str, side: &str, outward_index: u8) -> Option<String> {
    let face = if side == "bottom" { "Bot" } else { "Top" };
    let base = match kind {
        "soldermask" => "Soldermask",
        "peelable_mask" => "Peelablemask",
        "carbon_ink" => "Carbonmask",
        "gold_mask" => "Goldmask",
        "heatsink_mask" => "Heatsinkmask",
        "silver_mask" => "Silvermask",
        "tin_mask" => "Tinmask",
        _ => return None,
    };
    Some(format!("{base},{face},{outward_index}"))
}

fn mask_side(p: &Project, rec: &pcbcraft_doc::LayerRecord) -> &'static str {
    if let Some(s) = rec.side.as_deref() {
        return match s {
            "bottom" => "bottom",
            "internal" => "top",
            _ => "top",
        };
    }
    match p.layer_side(&rec.name).as_deref() {
        Some("bottom") => "bottom",
        _ => "top",
    }
}

/// Gerber package name for one mask stack row (canonical soldermask names stay dotted).
fn mask_stack_gerber_filename(
    rec: &pcbcraft_doc::LayerRecord,
    kind: &str,
    side: &str,
    canonical_soldermask: bool,
) -> String {
    if kind == "soldermask" && canonical_soldermask {
        if side == "bottom" {
            "pcb-B.Mask.gbr".into()
        } else {
            "pcb-F.Mask.gbr".into()
        }
    } else {
        format!("pcb-{}.gbr", rec.name.replace('.', "-"))
    }
}

fn mask_kind(rec: &pcbcraft_doc::LayerRecord) -> &str {
    match rec.kind.as_str() {
        "soldermask" => "soldermask",
        "custom" => rec.function.as_deref().unwrap_or("other"),
        other => other,
    }
}

/// Fab package mask keys to omit when the recorded stack already lists soldermask on that side.
pub(crate) fn fab_soldermask_keys_superseded_by_stack(p: &Project) -> Vec<&'static str> {
    let mut top = false;
    let mut bottom = false;
    for rec in &p.board.layer_records {
        if mask_kind(rec) != "soldermask" {
            continue;
        }
        if mask_side(p, rec) == "bottom" {
            bottom = true;
        } else {
            top = true;
        }
    }
    let mut out = Vec::new();
    if top {
        out.push("pcb-F.Mask.gbr");
    }
    if bottom {
        out.push("pcb-B.Mask.gbr");
    }
    out
}

/// Extra mask-layer Gerber files from the recorded stack (variants and outward index).
pub(crate) fn mask_stack_gerber_files_at(
    p: &Project,
    creation: &str,
) -> Result<BTreeMap<String, String>, String> {
    use crate::gerber::DEFAULT_MASK_MARGIN;
    p.validate()?;
    let rows: Vec<(usize, &pcbcraft_doc::LayerRecord)> = p
        .board
        .layer_records
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            matches!(
                mask_kind(r),
                "soldermask"
                    | "peelable_mask"
                    | "carbon_ink"
                    | "gold_mask"
                    | "heatsink_mask"
                    | "silver_mask"
                    | "tin_mask"
            )
        })
        .collect();
    if rows.is_empty() {
        return Ok(BTreeMap::new());
    }
    let mut top_rows: Vec<(usize, &pcbcraft_doc::LayerRecord)> = Vec::new();
    let mut bot_rows: Vec<(usize, &pcbcraft_doc::LayerRecord)> = Vec::new();
    for row in rows {
        if mask_side(p, row.1) == "bottom" {
            bot_rows.push(row);
        } else {
            top_rows.push(row);
        }
    }
    top_rows.sort_by_key(|(i, _)| *i);
    bot_rows.sort_by_key(|(i, _)| *i);
    let mut files = BTreeMap::new();
    for (side_rows, count_from_board) in [(top_rows, false), (bot_rows, true)] {
        let n = side_rows.len();
        let canonical_soldermask_rank = side_rows
            .iter()
            .enumerate()
            .filter(|(_, (_, rec))| mask_kind(rec) == "soldermask")
            .min_by_key(|(rank, _)| {
                if count_from_board {
                    (*rank + 1) as u8
                } else {
                    (n - *rank) as u8
                }
            })
            .map(|(rank, _)| rank);
        for (rank, (_, rec)) in side_rows.iter().enumerate() {
            let side = mask_side(p, rec);
            let kind = mask_kind(rec);
            let outward = if count_from_board {
                (rank + 1) as u8
            } else {
                (n - rank) as u8
            };
            let Some(function) = mask_row_file_function(kind, side, outward) else {
                continue;
            };
            let layer = if side == "bottom" {
                Layer::from_index(p.copper_layer_count().saturating_sub(1))?
            } else {
                Layer::Front
            };
            let canonical_soldermask =
                kind == "soldermask" && canonical_soldermask_rank == Some(rank);
            let name = mask_stack_gerber_filename(rec, kind, side, canonical_soldermask);
            let text = crate::gerber::gerber_mask_for_stack_row_at(
                p,
                layer,
                &function,
                DEFAULT_MASK_MARGIN,
                creation,
            )?;
            files.insert(name, text);
        }
    }
    Ok(files)
}

/// True when any via is filled and needs a Viafill Gerber file.
pub fn board_needs_viafill(p: &Project) -> bool {
    p.board.vias.iter().any(|v| {
        matches!(
            v.effective_covering(&p.board),
            ViaCovering::Filled | ViaCovering::FilledCovered | ViaCovering::FilledCapped
        )
    })
}

pub(crate) fn gerber_viafill_at(p: &Project, creation: &str) -> Result<String, String> {
    use crate::gerber::gerber_viafill_layer_at;
    gerber_viafill_layer_at(p, creation)
}

#[cfg(test)]
mod md5_tests {
    use super::gerber_md5_hex;

    #[test]
    fn md5_empty_string_matches_rfc_vector() {
        assert_eq!(gerber_md5_hex(""), "d41d8cd98f00b204e9800998ecf8427e");
    }
}
