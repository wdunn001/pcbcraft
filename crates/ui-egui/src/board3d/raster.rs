//! Deferred triangle raster for the 3D tab with studio lighting for egui.
//!
//! `board3d.rs` calls [`render`] when the picture changes. Mesh input comes from
//! `pcbcraft_io::board_mesh`. The view-only outline band is built in `board3d.rs`
//! from `board_carved_outline_rings` and passed in for drawing.
//!
//! # Rules
//! - Depth pass then shade, average, exposure, ACES filmic, sRGB. Order-independent.
//! - Lights follow the camera. Mask openings show plating. Silk skips open pads.
//!
//! # Dependencies
//! - crates/io/src/board_mesh.rs (`BoardMesh`, `PartKind`)
//! - crates/ui-egui/src/board3d.rs (`Basis`)
//!
//! # Do not
//! - Use the GPU; it runs in headless tests and the browser build.
//! - Start threads in the browser build. Native builds use the current rayon
//!   pool for bands of rows, and the picture never depends on its size.
use super::scene::{Drawable, Scene, TriSlice, box_corners, box_indices, prepare};
use super::{Basis, FOV_TAN, NEAR, V, cross, dot, sub, unit};
use pcbcraft_geom::Point;
use pcbcraft_io::{BoardMesh, MeshPart, PartKind, apply_matrix};
use std::collections::HashMap;

/// What to draw and how, besides the camera.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Look {
    /// Copper looks like gold plating when true, tin when false.
    pub gold: bool,
    /// Board outline edge band, sRGB from `theme::CanvasColors::board_edge`.
    pub edge: [u8; 3],
    pub selected: Option<pcbcraft_doc::Id>,
    /// Samples per axis; 1 while the camera moves, 2 when it rests.
    pub ss: usize,
    /// Solder mask colour, sRGB 0..255.
    pub mask: [u8; 3],
    /// Silkscreen ink colour, sRGB 0..255.
    pub silk: [u8; 3],
    /// When false, upward board slab faces use FR4 instead of solder mask tint.
    pub show_mask: bool,
}

/// Default solder mask: a deep green.
pub(super) const MASK_SRGB: [u8; 3] = [23, 86, 52];
/// Default silkscreen ink: off-white.
pub(super) const SILK_SRGB: [u8; 3] = [223, 227, 224];

type F3 = [f32; 3];

const BG: F3 = [0.0030, 0.0037, 0.0048]; // #0a0c0f in linear light
const FR4_SRGB: [u8; 3] = [186, 158, 102];
const PACKAGE_SRGB: [u8; 3] = [24, 25, 28];
const GOLD_SRGB: [u8; 3] = [217, 164, 65];
const TIN_SRGB: [u8; 3] = [201, 205, 211];

/// True when a shaded raster sample shows tin or gold copper, not mask or backdrop.
#[cfg(test)]
pub(super) fn pixel_reads_as_tin_copper(r: u8, g: u8, b: u8, a: u8) -> bool {
    if a == 0 {
        return false;
    }
    for base in [GOLD_SRGB, TIN_SRGB] {
        if r.abs_diff(base[0]) <= 48 && g.abs_diff(base[1]) <= 48 && b.abs_diff(base[2]) <= 48 {
            return true;
        }
    }
    let mx = r.max(g).max(b);
    let mn = r.min(g).min(b);
    mx > 120 && mx - mn < 55
}
/// Assembly marks: dark magenta, far from gold and tin in lightness and from the mask in hue.
const MARK_SRGB: [u8; 3] = [146, 16, 112];
const PICKED_SRGB: [u8; 3] = [255, 170, 30];
const EXPOSURE: f32 = 1.15;

fn lin(c: u8) -> f32 {
    let c = f32::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn lin3(c: [u8; 3]) -> F3 {
    [lin(c[0]), lin(c[1]), lin(c[2])]
}
fn lin3f(c: [f32; 3]) -> F3 {
    lin3([
        (c[0] * 255.0).clamp(0.0, 255.0) as u8,
        (c[1] * 255.0).clamp(0.0, 255.0) as u8,
        (c[2] * 255.0).clamp(0.0, 255.0) as u8,
    ])
}
fn mul3(a: F3, b: F3) -> F3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
fn scale3(a: F3, k: f32) -> F3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn add3(a: F3, b: F3) -> F3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mix3(a: F3, b: F3, t: f32) -> F3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
fn d3(a: F3, b: F3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn v3(a: V) -> F3 {
    [a[0] as f32, a[1] as f32, a[2] as f32]
}
fn norm3(a: F3) -> F3 {
    let n = d3(a, a).sqrt().max(1e-12);
    [a[0] / n, a[1] / n, a[2] / n]
}

/// ACES filmic curve (Narkowicz fit) on one channel, then the sRGB transfer.
fn display_exact(x: f32) -> f32 {
    let x = x * EXPOSURE;
    let t = (x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14);
    let t = t.clamp(0.0, 1.0);
    if t <= 0.003_130_8 {
        t * 12.92
    } else {
        1.055 * t.powf(1.0 / 2.4) - 0.055
    }
}

const LUT_TOP: f32 = 8.0;
const LUT_SIZE: usize = 4096;

/// [`display_exact`] through a table: a power per channel per pixel is the
/// slowest thing a still frame does otherwise.
fn display(x: f32) -> f32 {
    static LUT: std::sync::OnceLock<Vec<f32>> = std::sync::OnceLock::new();
    let lut = LUT.get_or_init(|| {
        (0..=LUT_SIZE)
            .map(|i| display_exact(i as f32 / LUT_SIZE as f32 * LUT_TOP))
            .collect()
    });
    let at = (x.max(0.0) / LUT_TOP * LUT_SIZE as f32).min(LUT_SIZE as f32 - 1.0);
    let i = at as usize;
    let f = at - i as f32;
    lut[i] + (lut[i + 1] - lut[i]) * f
}

/// The rig, in the view world: three directional lights and a bounce.
struct Rig {
    key: F3,
    fill: F3,
    rim: F3,
    bounce: F3,
    up: F3,
    eye: F3,
}
const KEY_COLOUR: F3 = [1.0, 0.86, 0.70];
const FILL_COLOUR: F3 = [0.82, 0.93, 0.80];
const RIM_COLOUR: F3 = [0.66, 0.78, 1.0];
const BOUNCE_COLOUR: F3 = [0.55, 0.50, 0.20];
const KEY_POWER: f32 = 0.95;
const FILL_POWER: f32 = 0.32;
const RIM_POWER: f32 = 0.55;
const BOUNCE_POWER: f32 = 0.10;

impl Rig {
    /// Light arriving on a surface with unit normal `n`, per channel.
    fn irradiance(&self, n: F3) -> F3 {
        let up = 0.5 + 0.5 * d3(n, self.up);
        // A dim studio: cool sky above, a warm dark floor below.
        let mut e = mix3([0.025, 0.022, 0.020], [0.085, 0.100, 0.125], up);
        e = add3(e, scale3(KEY_COLOUR, KEY_POWER * d3(n, self.key).max(0.0)));
        e = add3(
            e,
            scale3(FILL_COLOUR, FILL_POWER * d3(n, self.fill).max(0.0)),
        );
        e = add3(e, scale3(RIM_COLOUR, RIM_POWER * d3(n, self.rim).max(0.0)));
        add3(
            e,
            scale3(BOUNCE_COLOUR, BOUNCE_POWER * d3(n, self.bounce).max(0.0)),
        )
    }
    /// What a mirror-like surface sees along `r`: a small studio room made of
    /// the same lights, blurred by `k` (a high `k` is a sharp mirror).
    fn environment(&self, r: F3, k: f32) -> F3 {
        let sky = 0.5 + 0.5 * d3(r, self.up);
        let mut e = mix3([0.020, 0.018, 0.016], [0.10, 0.12, 0.15], sky);
        // The big soft box in front of the board, where the viewer stands.
        let front = (d3(r, self.eye) - 1.0) * 2.2;
        e = add3(e, scale3([0.36, 0.38, 0.40], front.exp()));
        let lobe = |dir: F3, colour: F3, power: f32, k: f32| {
            scale3(colour, power * ((d3(r, dir) - 1.0) * k).exp())
        };
        e = add3(e, lobe(self.key, KEY_COLOUR, 2.4, k));
        e = add3(e, lobe(self.fill, FILL_COLOUR, 0.8, k));
        add3(e, lobe(self.rim, RIM_COLOUR, 2.0, k))
    }
}

fn comb(a: V, x: f64, b: V, y: f64, c: V, z: f64) -> V {
    [
        a[0] * x + b[0] * y + c[0] * z,
        a[1] * x + b[1] * y + c[1] * z,
        a[2] * x + b[2] * y + c[2] * z,
    ]
}

/// What a triangle is made of and how light reaches it, computed once.
#[derive(Clone, Copy)]
struct Tri {
    n: F3,
    /// Diffuse colour times the light arriving on the face.
    diffuse: F3,
    /// Reflectance at normal incidence; zero for none.
    f0: F3,
    rough: f32,
    /// True when the sample needs a view vector for its reflection.
    shiny: bool,
    /// The same triangle seen under mask: diffuse colour when covered.
    covered: F3,
    /// Faces up on the board surface, so a contact shadow may fall on it.
    ground: bool,
}

const F_COPPER: u8 = 1;
const F_COVERED: u8 = 2;

/// Surface description before lighting.
struct Surface {
    albedo: F3,
    metal: f32,
    rough: f32,
}

fn surface(
    part: &pcbcraft_io::MeshPart,
    n: F3,
    up_facing: bool,
    look: &Look,
    mats: &Mats,
) -> Surface {
    let plastic = |c: F3, rough: f32| Surface {
        albedo: c,
        metal: 0.0,
        rough,
    };
    match part.kind {
        PartKind::Board if part.name == "outline" => Surface {
            albedo: lin3(look.edge),
            metal: 0.88,
            rough: 0.22,
        },
        PartKind::Board => {
            if up_facing && look.show_mask {
                plastic(mats.mask, 0.7)
            } else {
                plastic(mats.fr4, 0.96)
            }
        }
        PartKind::CopperTop | PartKind::CopperBottom => Surface {
            albedo: mats.copper,
            metal: if look.gold { 0.92 } else { 0.95 },
            rough: if look.gold { 0.27 } else { 0.40 },
        },
        PartKind::MarkTop | PartKind::MarkBottom => plastic(lin3(MARK_SRGB), 0.7),
        PartKind::MaskTop | PartKind::MaskBottom => plastic(mats.mask, 0.62),
        PartKind::SilkTop | PartKind::SilkBottom => plastic(mats.silk, 0.63),
        PartKind::Lead => Surface {
            albedo: part
                .color
                .or_else(|| part.prototype.as_ref().and_then(|p| p.color))
                .map_or(mats.tin, lin3f),
            metal: 1.0,
            rough: 0.44,
        },
        PartKind::Body => {
            let family = part.family.as_deref().unwrap_or("");
            let colour = part
                .color
                .or_else(|| part.prototype.as_ref().and_then(|p| p.color))
                .map(lin3f);
            match family {
                "radial" if n[2] > 0.9 || n[2] < -0.9 => Surface {
                    albedo: colour.unwrap_or(mats.tin),
                    metal: 0.9,
                    rough: 0.38,
                },
                "radial" => Surface {
                    albedo: colour.unwrap_or(lin3([20, 24, 32])),
                    metal: 0.3,
                    rough: 0.35,
                },
                "chip" => plastic(colour.unwrap_or(lin3([52, 46, 40])), 0.5),
                "axial" => plastic(colour.unwrap_or(lin3([190, 150, 96])), 0.6),
                "mark" => plastic(colour.unwrap_or(lin3([170, 172, 175])), 0.6),
                _ => plastic(colour.unwrap_or(mats.package), 0.42),
            }
        }
    }
}

struct Mats {
    mask: F3,
    mask_over: F3,
    fr4: F3,
    silk: F3,
    package: F3,
    copper: F3,
    tin: F3,
    picked: F3,
}

/// Light one visible triangle: its material, the light on its face, and the
/// colour it shows under mask. Called once per triangle that wins a sample.
fn make_tri(part: &MeshPart, nf: F3, look: &Look, mats: &Mats, rig: &Rig) -> Tri {
    let is_mask = matches!(part.kind, PartKind::MaskTop | PartKind::MaskBottom);
    let picked = part.component.is_some() && part.component == look.selected;
    let solid_outward = !matches!(part.kind, PartKind::Body | PartKind::Lead);
    let mut s = surface(part, nf, nf[2].abs() >= 0.7, look, mats);
    if picked {
        s.albedo = mats.picked;
        s.metal = 0.0;
    }
    let f0 = mix3([0.04f32; 3], s.albedo, s.metal);
    let irr = rig.irradiance(nf);
    let diffuse = scale3(mul3(s.albedo, irr), 1.0 - s.metal);
    let covered = if is_mask {
        mul3(mats.mask_over, irr)
    } else {
        diffuse
    };
    Tri {
        n: nf,
        diffuse,
        f0,
        rough: s.rough,
        shiny: s.metal > 0.2 || s.rough < 0.5,
        covered,
        ground: solid_outward && nf[2] > 0.5,
    }
}

/// View-only outline decoration: carved rings and the extruded band mesh.
#[derive(Clone, Debug, Default)]
pub(super) struct ViewOutline<'a> {
    pub band: Option<&'a MeshPart>,
    pub top_rings: &'a [Vec<Point>],
    pub thickness: f64,
}

/// Outward rim width for the view-only gold edge, in board millimetres.
const EDGE_RIM_MM: f64 = 0.35;

fn push_band_quad(part: &mut MeshPart, corners: [[f64; 3]; 4], outward_up: bool) {
    let base = part.positions.len() as u32;
    for c in corners {
        part.positions.push(c);
    }
    if outward_up {
        part.indices
            .extend([base, base + 1, base + 2, base, base + 2, base + 3]);
    } else {
        part.indices
            .extend([base, base + 2, base + 1, base, base + 3, base + 2]);
    }
}

/// Segment outward normal in the board plane for a counter-clockwise ring.
fn segment_outward(a: Point, b: Point) -> Option<(f64, f64)> {
    let dx = b.x - a.x;
    let dy = b.y - a.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 {
        return None;
    }
    Some((dy / len, -dx / len))
}

/// Mitered offset vertices for a counter-clockwise outer ring.
fn offset_vertices_outward(ring: &[Point], distance: f64) -> Vec<[f64; 2]> {
    let n = ring.len();
    if n < 3 {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let prev = ring[(i + n - 1) % n];
        let curr = ring[i];
        let next = ring[(i + 1) % n];
        let Some((n1x, n1y)) = segment_outward(prev, curr) else {
            out.push([curr.x, curr.y]);
            continue;
        };
        let Some((n2x, n2y)) = segment_outward(curr, next) else {
            out.push([curr.x, curr.y]);
            continue;
        };
        let mx = n1x + n2x;
        let my = n1y + n2y;
        let ml = (mx * mx + my * my).sqrt();
        // Miter scale is distance / dot along the bisector, capped at two times distance so
        // sharp corners stay at the limit instead of dropping to one times distance.
        let max_scale = 2.0 * distance;
        let (nx, ny, scale) = if ml < 1e-12 {
            // Full reversal: outward normals cancel. Offset along the incoming edge outward
            // normal by max_scale so length matches a corner just short of a full reversal.
            (n1x, n1y, max_scale)
        } else {
            let nx = mx / ml;
            let ny = my / ml;
            let dot = nx * n1x + ny * n1y;
            let scale = if dot > 1e-12 {
                (distance / dot).min(max_scale)
            } else {
                max_scale
            };
            (nx, ny, scale)
        };
        out.push([curr.x + nx * scale, curr.y + ny * scale]);
    }
    out
}

/// Outer-outline gold band for the view only: offset side walls plus top and bottom rims.
pub(super) fn outline_edge_band_from_ring(ring: &[Point], thickness: f64) -> MeshPart {
    let mut part = MeshPart {
        kind: PartKind::Board,
        name: "outline".into(),
        component: None,
        family: None,
        height_source: None,
        model: None,
        color: None,
        prototype: None,
        instance: None,
        materials: vec![],
        authored_colors: vec![],
        positions: vec![],
        indices: vec![],
    };
    if ring.len() < 3 {
        return part;
    }
    let offset = offset_vertices_outward(ring, EDGE_RIM_MM);
    if offset.len() != ring.len() {
        return part;
    }
    for i in 0..ring.len() {
        let a = ring[i];
        let b = ring[(i + 1) % ring.len()];
        let oa = offset[i];
        let ob = offset[(i + 1) % ring.len()];
        push_band_quad(
            &mut part,
            [
                [oa[0], oa[1], 0.0],
                [ob[0], ob[1], 0.0],
                [ob[0], ob[1], thickness],
                [oa[0], oa[1], thickness],
            ],
            true,
        );
        push_band_quad(
            &mut part,
            [
                [a.x, a.y, thickness],
                [b.x, b.y, thickness],
                [ob[0], ob[1], thickness],
                [oa[0], oa[1], thickness],
            ],
            false,
        );
        push_band_quad(
            &mut part,
            [
                [a.x, a.y, 0.0],
                [b.x, b.y, 0.0],
                [ob[0], ob[1], 0.0],
                [oa[0], oa[1], 0.0],
            ],
            true,
        );
    }
    part
}

/// One mesh holding every carved outer ring's edge walls.
pub(super) fn merge_outline_bands(rings: &[Vec<Point>], thickness: f64) -> Option<MeshPart> {
    let mut merged: Option<MeshPart> = None;
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        let piece = outline_edge_band_from_ring(ring, thickness);
        if piece.indices.is_empty() {
            continue;
        }
        match &mut merged {
            None => merged = Some(piece),
            Some(dest) => {
                let base = dest.positions.len() as u32;
                dest.positions.extend_from_slice(&piece.positions);
                dest.indices
                    .extend(piece.indices.into_iter().map(|i| i + base));
            }
        }
    }
    merged
}

/// Draw the mesh at `w` by `h` pixels.
///
/// Why: a painter-ordered triangle soup cannot hold coplanar layers apart; a
/// depth buffer can, and it costs little on a board.
///
/// # Rules
/// - Triangles with a corner behind the near plane are dropped, not clipped.
/// - Both faces draw, lit from the side that faces the camera.
/// - Parts draw in mesh order: copper, then mask, then silk, then bodies; the
///   mask and silk rules above lean on that order.
///
/// # Do not
/// - Call it every frame; `board3d.rs` caches the image.
pub(super) fn render(
    mesh: &BoardMesh,
    basis: &Basis,
    w: usize,
    h: usize,
    look: &Look,
    outline: ViewOutline<'_>,
) -> egui::ColorImage {
    let ss = look.ss.max(1);
    let (sw, sh) = (w * ss, h * ss);
    let focal = sh as f64 / 2.0 / FOV_TAN;
    let (cx, cy) = (sw as f64 / 2.0, sh as f64 / 2.0);
    let mut depth = vec![0.0f32; sw * sh];
    let mut ids = vec![0u32; sw * sh];
    let mut flags = vec![0u8; sw * sh];

    let toward_eye = [-basis.fwd[0], -basis.fwd[1], -basis.fwd[2]];
    // Seen from below the board, the face leans the other way: the rig turns over
    // with the camera so the underside is lit like the top, not from behind.
    let flipped = toward_eye[2] < 0.0;
    let basis_up = if flipped {
        [-basis.up[0], -basis.up[1], -basis.up[2]]
    } else {
        basis.up
    };
    // Upper right at about 46 degrees, a cool rim from behind, a soft fill from the left.
    let key = unit(comb(basis_up, 0.72, basis.right, 0.62, toward_eye, 0.55));
    let fill = unit(comb(basis_up, 0.30, basis.right, -0.85, toward_eye, 0.50));
    let rim = unit(comb(basis_up, 0.45, basis.right, -0.25, toward_eye, -0.85));
    let bounce = unit(comb(basis_up, -0.8, basis.right, 0.1, toward_eye, 0.45));
    let rig = Rig {
        key: v3(key),
        fill: v3(fill),
        rim: v3(rim),
        bounce: v3(bounce),
        up: v3(basis_up),
        eye: v3(toward_eye),
    };
    let mats = {
        let mask = lin3(look.mask);
        let copper = lin3(if look.gold { GOLD_SRGB } else { TIN_SRGB });
        Mats {
            mask,
            // Copper shows through the thin mask: lighter and warmer.
            mask_over: mix3(scale3(mask, 1.3), scale3(lin3(GOLD_SRGB), 0.35), 0.09),
            fr4: lin3(FR4_SRGB),
            silk: lin3(look.silk),
            package: lin3(PACKAGE_SRGB),
            copper,
            tin: lin3(TIN_SRGB),
            picked: lin3(PICKED_SRGB),
        }
    };

    let edge_part = outline.band.filter(|p| !p.indices.is_empty());
    let mut part_list: Vec<&MeshPart> = mesh.parts.iter().collect();
    let mut scene = prepare(mesh, basis, sw, sh, focal, cx, cy, ss);
    if let Some(edge) = edge_part {
        part_list.push(edge);
        // Before board solids so equal depth keeps the edge colour instead of FR4.
        scene.drawables.insert(
            0,
            Drawable::Tris {
                part: edge,
                slice: TriSlice {
                    positions: &edge.positions,
                    indices: &edge.indices,
                },
            },
        );
    }
    let view = DepthView {
        sw,
        sh,
        focal,
        cx,
        cy,
        ss,
    };
    let part_index = part_index_map(&part_list);
    let workers = workers();
    // One thread draws each triangle as it is planned; bands need the whole list.
    let table = if workers > 1 {
        let mut planned = Vec::new();
        let table = plan_depth(&scene, &part_index, basis, view, |tri| planned.push(tri));
        draw_depth_parallel(
            &planned,
            sw,
            workers,
            &mut depth,
            &mut ids,
            &mut flags,
            &|| {},
        );
        table
    } else {
        plan_depth(&scene, &part_index, basis, view, |tri| {
            draw_triangle(&tri, sw, 0, &mut depth, &mut ids, &mut flags);
        })
    };

    // Lit triangles are made once per visible face: most of the table is never seen.
    let mut slot = vec![0u32; table.len()];
    let mut lit: Vec<Tri> = Vec::new();
    for &id in &ids {
        let id = id as usize;
        if id != 0 && slot[id - 1] == 0 {
            let (pi, nf) = table[id - 1];
            lit.push(make_tri(part_list[pi], nf, look, &mats, &rig));
            slot[id - 1] = lit.len() as u32;
        }
    }
    let shadow = contact_shadow(mesh, basis, w, h);
    let board_shadow = board_drop_shadow(basis, &rig, w, h, outline.top_rings, outline.thickness);
    let shade = Shade {
        w,
        h,
        ss,
        sw,
        sh,
        right: v3(basis.right),
        up: v3(basis.up),
        fwd: v3(basis.fwd),
        ids: &ids,
        flags: &flags,
        shadow: &shadow,
        board_shadow: &board_shadow,
        rig: &rig,
        slot: &slot,
        lit: &lit,
    };
    let mut out = vec![egui::Color32::BLACK; w * h];
    if workers > 1 {
        shade.parallel(&mut out, &|| {});
    } else {
        shade.serial(&mut out);
    }
    egui::ColorImage::new([w, h], out)
}

/// Threads of the rayon pool the caller runs in; always 1 in the browser.
fn workers() -> usize {
    #[cfg(target_arch = "wasm32")]
    {
        1
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        rayon::current_num_threads()
    }
}

/// Supersampled frame size and projection shared by the depth steps.
#[derive(Clone, Copy)]
struct DepthView {
    sw: usize,
    sh: usize,
    focal: f64,
    cx: f64,
    cy: f64,
    ss: usize,
}

/// One screen triangle ready for the depth buffer.
struct DepthTri {
    id: u32,
    is_mask: bool,
    is_copper: bool,
    is_silk: bool,
    /// Screen x, screen y and 1/z of the three corners.
    corners: [(f64, f64, f64); 3],
    /// Change of 1/z per pixel to the right and down.
    dx: f64,
    dy: f64,
    x0: usize,
    x1: usize,
    y0: usize,
    y1: usize,
}

/// Map each part reference to its index in the render part list.
fn part_index_map(parts: &[&MeshPart]) -> HashMap<*const MeshPart, usize> {
    parts
        .iter()
        .enumerate()
        .map(|(i, part)| (*part as *const MeshPart, i))
        .collect()
}

/// Project, cull and number every triangle of the scene, in scene order.
///
/// Hands each screen triangle to `emit` and returns, per id, the index into
/// the part list and the lit normal. A drawable whose part is not in
/// `part_index` is skipped.
fn plan_depth(
    scene: &Scene<'_>,
    part_index: &HashMap<*const MeshPart, usize>,
    basis: &Basis,
    view: DepthView,
    mut emit: impl FnMut(DepthTri),
) -> Vec<(usize, F3)> {
    let DepthView {
        sw,
        sh,
        focal,
        cx,
        cy,
        ss,
    } = view;
    let mut table: Vec<(usize, F3)> = Vec::new();
    for draw in &scene.drawables {
        // Instanced bodies and level-of-detail boxes become world-space triangles here.
        let owned_positions: Vec<[f64; 3]>;
        let owned_indices: Vec<u32>;
        let (part, positions, indices): (&MeshPart, &[[f64; 3]], &[u32]) = match *draw {
            Drawable::Tris { part, slice } => (part, slice.positions, slice.indices),
            Drawable::Instanced { part, index_len } => {
                let (Some(proto), Some(m)) = (&part.prototype, &part.instance) else {
                    continue;
                };
                owned_positions = proto
                    .positions
                    .iter()
                    .map(|p| apply_matrix(m, *p))
                    .collect();
                (part, &owned_positions[..], &proto.indices[..index_len])
            }
            Drawable::Box { part, min, max } => {
                owned_positions = box_corners(min, max).to_vec();
                owned_indices = box_indices()
                    .iter()
                    .flat_map(|f| f.iter().map(|&i| i as u32))
                    .collect();
                (part, &owned_positions[..], &owned_indices[..])
            }
        };
        let Some(&pi) = part_index.get(&(part as *const MeshPart)) else {
            continue;
        };
        let is_mask = matches!(part.kind, PartKind::MaskTop | PartKind::MaskBottom);
        let is_copper = matches!(
            part.kind,
            PartKind::CopperTop | PartKind::CopperBottom | PartKind::MarkTop | PartKind::MarkBottom
        );
        let is_silk = matches!(part.kind, PartKind::SilkTop | PartKind::SilkBottom);
        let solid_outward = !matches!(part.kind, PartKind::Body | PartKind::Lead);
        let cam: Vec<Option<(f64, f64, f64, V)>> = positions
            .iter()
            .map(|p| {
                let world = *p;
                let rel = sub(world, basis.eye);
                let z = dot(rel, basis.fwd);
                if z <= NEAR {
                    return None;
                }
                let x = dot(rel, basis.right);
                let y = dot(rel, basis.up);
                Some((cx + x / z * focal, cy - y / z * focal, 1.0 / z, world))
            })
            .collect();
        for tri in indices.as_chunks::<3>().0.iter() {
            let (Some(Some(a)), Some(Some(b)), Some(Some(c))) = (
                cam.get(tri[0] as usize),
                cam.get(tri[1] as usize),
                cam.get(tri[2] as usize),
            ) else {
                continue;
            };
            let area = (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0);
            if area.abs() < 1e-12 {
                continue;
            }
            let x0 = a.0.min(b.0).min(c.0).floor().max(0.0) as usize;
            let x1 = (a.0.max(b.0).max(c.0).ceil().max(0.0) as usize).min(sw.saturating_sub(1));
            let y0 = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
            let y1 = (a.1.max(b.1).max(c.1).ceil().max(0.0) as usize).min(sh.saturating_sub(1));
            if x0 > x1 || y0 > y1 {
                continue;
            }
            // While the camera moves, specks under a pixel are not worth the time.
            if ss == 1 && x1 - x0 <= 1 && y1 - y0 <= 1 {
                continue;
            }
            let mut n = unit(cross(sub(b.3, a.3), sub(c.3, a.3)));
            let facing = dot(n, sub(basis.eye, a.3));
            if solid_outward {
                // Closed solids are wound outward: the far side is never seen.
                if facing <= 0.0 {
                    continue;
                }
            } else if facing < 0.0 {
                n = [-n[0], -n[1], -n[2]];
            }
            let nf = v3(n);
            let id = table.len() as u32 + 1;
            table.push((pi, nf));
            // Depth is linear in screen space once taken as 1/z: a plane.
            let dx = ((b.2 - a.2) * (c.1 - a.1) - (c.2 - a.2) * (b.1 - a.1)) / area;
            let dy = ((c.2 - a.2) * (b.0 - a.0) - (b.2 - a.2) * (c.0 - a.0)) / area;
            emit(DepthTri {
                id,
                is_mask,
                is_copper,
                is_silk,
                corners: [(a.0, a.1, a.2), (b.0, b.1, b.2), (c.0, c.1, c.2)],
                dx,
                dy,
                x0,
                x1,
                y0,
                y1,
            });
        }
    }
    table
}

/// Depth test one triangle into a band of whole rows that starts at row `band_y0`.
///
/// # Rules
/// - Callers keep mesh order, so a band holds what a whole frame would.
fn draw_triangle(
    tri: &DepthTri,
    sw: usize,
    band_y0: usize,
    depth: &mut [f32],
    ids: &mut [u32],
    flags: &mut [u8],
) {
    let Some(rows) = depth.len().checked_div(sw) else {
        return;
    };
    let Some(band_last) = (band_y0 + rows).checked_sub(1) else {
        return;
    };
    let [a, b, c] = tri.corners;
    let edges = [(a, b), (b, c), (c, a)];
    for py in tri.y0.max(band_y0)..=tri.y1.min(band_last) {
        let fy = py as f64 + 0.5;
        let (mut xl, mut xr) = (f64::INFINITY, f64::NEG_INFINITY);
        for (p, q) in edges {
            if (p.1 <= fy) != (q.1 <= fy) {
                let x = p.0 + (fy - p.1) / (q.1 - p.1) * (q.0 - p.0);
                xl = xl.min(x);
                xr = xr.max(x);
            }
        }
        if xl > xr {
            continue;
        }
        let first = ((xl - 0.5).ceil().max(tri.x0 as f64)) as usize;
        let last = ((xr - 0.5).floor().min(tri.x1 as f64)) as usize;
        if (xr - 0.5).floor() < first as f64 {
            continue;
        }
        let row = (py - band_y0) * sw;
        for px in first..=last {
            let iz = (a.2 + tri.dx * (px as f64 + 0.5 - a.0) + tri.dy * (fy - a.1)) as f32;
            let at = row + px;
            if iz > depth[at] {
                let old = flags[at];
                // Ink never lies over an exposed pad: the mask opening clips it.
                if tri.is_silk && old & F_COPPER != 0 {
                    continue;
                }
                // Copper no deeper than the mask is thick shows through it.
                let covers = tri.is_mask
                    && old & F_COPPER != 0
                    && depth[at] > 0.0
                    && (1.0 / depth[at] as f64 - 1.0 / iz as f64) < 0.08;
                depth[at] = iz;
                ids[at] = tri.id;
                flags[at] = if tri.is_copper {
                    F_COPPER
                } else if covers {
                    F_COVERED
                } else {
                    0
                };
            }
        }
    }
}

/// Rows per band: a few bands per worker, so a busy part of the frame is shared.
fn band_rows(rows: usize, workers: usize) -> usize {
    rows.div_ceil(workers.max(1) * 4).max(1)
}

/// [`draw_triangle`] over bands of rows in the current rayon pool.
///
/// `on_band` runs as each band starts, so a test can see bands overlap.
fn draw_depth_parallel(
    tris: &[DepthTri],
    sw: usize,
    workers: usize,
    depth: &mut [f32],
    ids: &mut [u32],
    flags: &mut [u8],
    on_band: &(dyn Fn() + Sync),
) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;
        let Some(rows) = depth.len().checked_div(sw).filter(|&rows| rows > 0) else {
            return;
        };
        let height = band_rows(rows, workers);
        depth
            .par_chunks_mut(height * sw)
            .zip(ids.par_chunks_mut(height * sw))
            .zip(flags.par_chunks_mut(height * sw))
            .enumerate()
            .for_each(|(band, ((depth, ids), flags))| {
                on_band();
                for tri in tris {
                    draw_triangle(tri, sw, band * height, depth, ids, flags);
                }
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (workers, on_band);
        for tri in tris {
            draw_triangle(tri, sw, 0, depth, ids, flags);
        }
    }
}

/// The last colour of a run inside one flat face: triangle id, flags and colour.
type Flat = Option<(u32, u8, egui::Color32)>;

/// Read-only inputs of the shade pass: samples averaged into pixels in linear light.
struct Shade<'a> {
    w: usize,
    h: usize,
    ss: usize,
    sw: usize,
    sh: usize,
    right: F3,
    up: F3,
    fwd: F3,
    ids: &'a [u32],
    flags: &'a [u8],
    /// Contact shadow of the parts on the board, per output pixel.
    shadow: &'a [u8],
    /// Soft shadow of the board on the backdrop, per output pixel.
    board_shadow: &'a [u8],
    rig: &'a Rig,
    slot: &'a [u32],
    lit: &'a [Tri],
}

impl Shade<'_> {
    /// Whether every sample of the pixel is the same triangle; false at one sample.
    fn uniform(&self, x: usize, y: usize) -> bool {
        let (ss, sw) = (self.ss, self.sw);
        let first = (y * ss) * sw + x * ss;
        ss > 1
            && (0..ss).all(|dy| {
                (0..ss).all(|dx| {
                    let at = (y * ss + dy) * sw + x * ss + dx;
                    self.ids[at] == self.ids[first] && self.flags[at] == self.flags[first]
                })
            })
    }

    /// The face and flags of a pixel that may repeat its neighbour's colour;
    /// `uniform` is what [`Shade::uniform`] said for it.
    fn run_key(&self, x: usize, y: usize, uniform: bool) -> Option<(u32, u8)> {
        let first = (y * self.ss) * self.sw + x * self.ss;
        let id = self.ids[first];
        (id != 0 && (self.ss == 1 || uniform) && self.shadow[y * self.w + x] == 0)
            .then_some((id, self.flags[first]))
    }

    /// Shade row `y` into `out`, reusing and updating the colour carried in `flat`.
    fn row(&self, y: usize, flat: &mut Flat, out: &mut [egui::Color32]) {
        let (ss, sw, sh, w) = (self.ss, self.sw, self.sh, self.w);
        let tan = FOV_TAN as f32;
        let (right, up, fwd) = (self.right, self.up, self.fwd);
        let inv = 1.0 / (ss * ss) as f32;
        let (fw, fh) = (w as f32, self.h as f32);
        for (x, pixel) in out.iter_mut().enumerate() {
            let mut sum = [0.0f32; 3];
            // Inside a face every sample of the pixel is the same triangle: shade once.
            let uniform = self.uniform(x, y);
            // A flat, shadow-free run of one triangle repeats its last pixel.
            let key = self.run_key(x, y, uniform);
            if let (Some(key), Some((id, flags, colour))) = (key, *flat)
                && key == (id, flags)
            {
                *pixel = colour;
                continue;
            }
            let (rows, cols, weight) = if uniform {
                (1, 1, (ss * ss) as f32)
            } else {
                (ss, ss, 1.0)
            };
            for dy in 0..rows {
                let sy = y * ss + dy;
                let ndc_y = -((sy as f32 + 0.5) / sh as f32 * 2.0 - 1.0) * tan;
                for dx in 0..cols {
                    let sx = x * ss + dx;
                    let at = sy * sw + sx;
                    let id = self.ids[at] as usize;
                    let c = if id == 0 {
                        let mut c = backdrop(x as f32 / fw, y as f32 / fh);
                        let dark = self.board_shadow[y * w + x];
                        if dark > 0 {
                            c = scale3(c, 1.0 - f32::from(dark) / 255.0);
                        }
                        c
                    } else {
                        let t = &self.lit[self.slot[id - 1] as usize - 1];
                        let mut c = if self.flags[at] & F_COVERED != 0 {
                            t.covered
                        } else {
                            t.diffuse
                        };
                        if t.ground {
                            let dark = self.shadow[y * w + x];
                            c = scale3(c, 1.0 - f32::from(dark) / 255.0);
                        }
                        if t.shiny {
                            let ndc_x = ((sx as f32 + 0.5) / sw as f32 * 2.0 - 1.0)
                                * tan
                                * (sw as f32 / sh as f32);
                            let ray = norm3([
                                fwd[0] + right[0] * ndc_x + up[0] * ndc_y,
                                fwd[1] + right[1] * ndc_x + up[1] * ndc_y,
                                fwd[2] + right[2] * ndc_x + up[2] * ndc_y,
                            ]);
                            let v = [-ray[0], -ray[1], -ray[2]];
                            let nv = d3(t.n, v).max(0.0);
                            let r = [
                                2.0 * nv * t.n[0] - v[0],
                                2.0 * nv * t.n[1] - v[1],
                                2.0 * nv * t.n[2] - v[2],
                            ];
                            let k = 6.0 + (1.0 - t.rough).powi(3) * 400.0;
                            let env = self.rig.environment(r, k);
                            let fres = (1.0 - nv).powi(5);
                            let gloss = (1.0 - t.rough).max(0.04);
                            let f = [
                                t.f0[0] + (gloss - t.f0[0]).max(0.0) * fres,
                                t.f0[1] + (gloss - t.f0[1]).max(0.0) * fres,
                                t.f0[2] + (gloss - t.f0[2]).max(0.0) * fres,
                            ];
                            c = add3(c, mul3(f, env));
                        }
                        c
                    };
                    sum = add3(sum, scale3(c, weight));
                }
            }
            // Ordered dither so the near-black backdrop does not band.
            let dither = (((x * 7 + y * 13) % 16) as f32 / 16.0 - 0.5) / 255.0;
            let px = [
                display(sum[0] * inv) + dither,
                display(sum[1] * inv) + dither,
                display(sum[2] * inv) + dither,
            ];
            let colour = egui::Color32::from_rgb(
                (px[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (px[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
                (px[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u8,
            );
            *flat = key.and_then(|(id, flags)| {
                let lit = &self.lit[self.slot[id as usize - 1] as usize - 1];
                (!lit.shiny).then_some((id, flags, colour))
            });
            *pixel = colour;
        }
    }

    /// Every row in order, the flat colour carried from one row to the next.
    fn serial(&self, out: &mut [egui::Color32]) {
        let mut flat = None;
        for (y, row) in out.chunks_mut(self.w.max(1)).enumerate() {
            self.row(y, &mut flat, row);
        }
    }

    /// Rows in the current rayon pool, then the carry between rows put back.
    ///
    /// Why: [`Shade::serial`] may start a row with the last colour of the row
    /// above. Only the leading run of one face can take it, so those pixels
    /// are repainted in order afterwards and both paths give the same picture.
    ///
    /// `on_row` runs as each row starts, so a test can see rows overlap.
    fn parallel(&self, out: &mut [egui::Color32], on_row: &(dyn Fn() + Sync)) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            let w = self.w.max(1);
            let ends: Vec<Flat> = out
                .par_chunks_mut(w)
                .enumerate()
                .map(|(y, row)| {
                    on_row();
                    let mut flat = None;
                    self.row(y, &mut flat, row);
                    flat
                })
                .collect();
            let mut carried: Flat = None;
            for (y, (row, end)) in out.chunks_mut(w).zip(ends).enumerate() {
                if let Some((id, flags, colour)) = carried {
                    let lead = (0..row.len())
                        .take_while(|&x| {
                            self.run_key(x, y, self.uniform(x, y)) == Some((id, flags))
                        })
                        .count();
                    row[..lead].fill(colour);
                    // A row that is all one face hands the same colour on.
                    if lead == row.len() {
                        continue;
                    }
                }
                carried = end;
            }
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = on_row;
            self.serial(out);
        }
    }
}

/// Near-black studio backdrop with a soft pool of light under the board and a
/// vignette; `u` and `v` run 0..1 across the picture.
fn backdrop(u: f32, v: f32) -> F3 {
    let (dx, dy) = (u - 0.5, (v - 0.55) * 1.15);
    let r2 = dx * dx + dy * dy;
    let pool = (1.0 - r2 * 5.0).max(0.0);
    let vignette = (1.0 - r2 * 1.1).clamp(0.2, 1.0);
    add3(
        scale3(BG, vignette),
        scale3([0.0090, 0.0105, 0.0130], pool * pool),
    )
}

/// Soft shadow on the backdrop under the projected top outline, shifted opposite the key.
fn board_drop_shadow(
    basis: &Basis,
    rig: &Rig,
    w: usize,
    h: usize,
    top_rings: &[Vec<Point>],
    z_top: f64,
) -> Vec<u8> {
    let mut map = vec![0u8; w * h];
    if top_rings.is_empty() {
        return map;
    }
    let focal = h as f64 / 2.0 / FOV_TAN;
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let project = |p: V| -> Option<(f64, f64)> {
        let rel = sub(p, basis.eye);
        let z = dot(rel, basis.fwd);
        (z > NEAR).then(|| {
            (
                cx + dot(rel, basis.right) / z * focal,
                cy - dot(rel, basis.up) / z * focal,
            )
        })
    };
    let along_right = f64::from(rig.key[0]) * basis.right[0]
        + f64::from(rig.key[1]) * basis.right[1]
        + f64::from(rig.key[2]) * basis.right[2];
    let along_up = f64::from(rig.key[0]) * basis.up[0]
        + f64::from(rig.key[1]) * basis.up[1]
        + f64::from(rig.key[2]) * basis.up[2];
    for ring in top_rings {
        if ring.len() < 3 {
            continue;
        }
        let mut screen: Vec<(f64, f64)> = Vec::with_capacity(ring.len());
        let mut ok = true;
        for p in ring {
            let Some(s) = project([p.x, p.y, z_top]) else {
                ok = false;
                break;
            };
            screen.push(s);
        }
        if !ok {
            continue;
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for &(sx, sy) in &screen {
            min_x = min_x.min(sx);
            min_y = min_y.min(sy);
            max_x = max_x.max(sx);
            max_y = max_y.max(sy);
        }
        let span_x = (max_x - min_x).max(1.0);
        let span_y = (max_y - min_y).max(1.0);
        let shift_x = -along_right * span_x * 0.06;
        let shift_y = along_up * span_y * 0.05;
        let shifted: Vec<(f64, f64)> = screen
            .iter()
            .map(|(x, y)| (x + shift_x, y + shift_y))
            .collect();
        fill_polygon(&mut map, w, h, &shifted, 72);
    }
    blur(&mut map, w, h);
    blur(&mut map, w, h);
    map
}

/// Soft contact shadow under part bodies: darkness 0..255 per output pixel.
///
/// Why: a flat-shaded board gives parts nothing to sit on. Each body's
/// footprint grows into four nested rings of rising darkness on the board
/// plane; the result is blurred, and only faces up on the board surface
/// take it, so it costs a few small polygons and two box blurs, never a
/// per-pixel search.
///
/// # Rules
/// - Rings are star polygons around the footprint centre, fanned into triangles.
/// - Only the bottom ring of each body counts; marks and leads add nothing.
fn contact_shadow(mesh: &BoardMesh, basis: &Basis, w: usize, h: usize) -> Vec<u8> {
    let mut map = vec![0u8; w * h];
    let focal = h as f64 / 2.0 / FOV_TAN;
    let (cx, cy) = (w as f64 / 2.0, h as f64 / 2.0);
    let project = |p: V| -> Option<(f64, f64)> {
        let world = p;
        let rel = sub(world, basis.eye);
        let z = dot(rel, basis.fwd);
        (z > NEAR).then(|| {
            (
                cx + dot(rel, basis.right) / z * focal,
                cy - dot(rel, basis.up) / z * focal,
            )
        })
    };
    const RINGS: [(f64, u8); 4] = [(1.0, 46), (0.72, 78), (0.46, 108), (0.2, 140)];
    for part in &mesh.parts {
        if part.kind != PartKind::Body || part.family.as_deref() == Some("mark") {
            continue;
        }
        let Some((lo, hi)) = part.bounds() else {
            continue;
        };
        let height = hi[2] - lo[2];
        let reach = (0.35 + 0.55 * height).clamp(0.3, 2.4);
        let mut foot: Vec<(f64, f64)> = part
            .positions
            .iter()
            .filter(|p| p[2] <= lo[2] + 1e-6)
            .map(|p| (p[0], p[1]))
            .collect();
        if foot.len() < 3 {
            continue;
        }
        foot.dedup();
        let (mx, my) = (
            foot.iter().map(|p| p.0).sum::<f64>() / foot.len() as f64,
            foot.iter().map(|p| p.1).sum::<f64>() / foot.len() as f64,
        );
        foot.sort_by(|a, b| {
            (a.1 - my)
                .atan2(a.0 - mx)
                .total_cmp(&(b.1 - my).atan2(b.0 - mx))
        });
        for (grow, dark) in RINGS {
            let ring: Option<Vec<(f64, f64)>> = foot
                .iter()
                .map(|p| {
                    let (dx, dy) = (p.0 - mx, p.1 - my);
                    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
                    let k = (len + reach * grow) / len;
                    project([mx + dx * k, my + dy * k, lo[2]])
                })
                .collect();
            let Some(ring) = ring else { continue };
            let centre = project([mx, my, lo[2]]);
            let Some(centre) = centre else { continue };
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                fill_triangle(&mut map, w, h, centre, a, b, dark);
            }
        }
    }
    blur(&mut map, w, h);
    blur(&mut map, w, h);
    map
}

/// Write `value` under every pixel centre inside a simple polygon (even-odd).
fn fill_polygon(map: &mut [u8], w: usize, h: usize, points: &[(f64, f64)], value: u8) {
    if points.len() < 3 {
        return;
    }
    let y0 = points
        .iter()
        .map(|p| p.1)
        .fold(f64::INFINITY, f64::min)
        .floor()
        .max(0.0) as usize;
    let y1 = (points
        .iter()
        .map(|p| p.1)
        .fold(f64::NEG_INFINITY, f64::max)
        .ceil()
        .max(0.0) as usize)
        .min(h.saturating_sub(1));
    for py in y0..=y1 {
        let fy = py as f64 + 0.5;
        let mut xs: Vec<f64> = Vec::new();
        let n = points.len();
        for i in 0..n {
            let a = points[i];
            let b = points[(i + 1) % n];
            if (a.1 <= fy) != (b.1 <= fy) {
                let x = a.0 + (fy - a.1) / (b.1 - a.1) * (b.0 - a.0);
                xs.push(x);
            }
        }
        xs.sort_by(|left, right| left.total_cmp(right));
        let mut i = 0;
        while i + 1 < xs.len() {
            let xl = xs[i];
            let xr = xs[i + 1];
            let first = (xl - 0.5).ceil().max(0.0) as usize;
            let last = ((xr - 0.5).floor().max(-1.0) + 1.0).min(w as f64) as usize;
            for px in first..last {
                let at = py * w + px;
                map[at] = map[at].max(value);
            }
            i += 2;
        }
    }
}

/// Write `value` into every pixel centre inside the triangle, keeping the larger.
fn fill_triangle(
    map: &mut [u8],
    w: usize,
    h: usize,
    a: (f64, f64),
    b: (f64, f64),
    c: (f64, f64),
    value: u8,
) {
    let y0 = a.1.min(b.1).min(c.1).floor().max(0.0) as usize;
    let y1 = (a.1.max(b.1).max(c.1).ceil().max(0.0) as usize).min(h.saturating_sub(1));
    for py in y0..=y1 {
        let fy = py as f64 + 0.5;
        let (mut xl, mut xr) = (f64::INFINITY, f64::NEG_INFINITY);
        for (p, q) in [(a, b), (b, c), (c, a)] {
            if (p.1 <= fy) != (q.1 <= fy) {
                let x = p.0 + (fy - p.1) / (q.1 - p.1) * (q.0 - p.0);
                xl = xl.min(x);
                xr = xr.max(x);
            }
        }
        if xl > xr {
            continue;
        }
        let first = (xl - 0.5).ceil().max(0.0) as usize;
        let last = ((xr - 0.5).floor().max(-1.0) + 1.0).min(w as f64) as usize;
        for px in first..last {
            let at = py * w + px;
            map[at] = map[at].max(value);
        }
    }
}

/// One 3 by 3 box blur in place, as a horizontal then a vertical pass.
fn blur(map: &mut [u8], w: usize, h: usize) {
    if w < 3 || h < 3 {
        return;
    }
    let mut mid = vec![0u16; w * h];
    for y in 0..h {
        for x in 1..w - 1 {
            let i = y * w + x;
            mid[i] = u16::from(map[i - 1]) + u16::from(map[i]) + u16::from(map[i + 1]);
        }
    }
    for y in 1..h - 1 {
        for x in 1..w - 1 {
            let i = y * w + x;
            map[i] = ((mid[i - w] + mid[i] + mid[i + w]) / 9) as u8;
        }
    }
}

#[cfg(test)]
mod mark_tests {
    use super::*;
    /// Cap on offset length as a multiple of distance in [`offset_vertices_outward`] tests.
    const EDGE_BAND_MITER_MAX_SCALE: f64 = 2.0;
    use crate::board3d::View3d;
    use pcbcraft_doc::Project;
    use pcbcraft_io::{MeshLayers, board_mesh};
    use std::f64::consts::FRAC_PI_2;
    #[cfg(not(target_arch = "wasm32"))]
    use std::sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    };

    fn tin_pixels(image: &egui::ColorImage) -> usize {
        image
            .pixels
            .iter()
            .filter(|p| {
                let [r, g, b, a] = p.to_srgba_unmultiplied();
                pixel_reads_as_tin_copper(r, g, b, a)
            })
            .count()
    }

    #[test]
    fn upward_top_copper_faces_the_camera_from_above() -> Result<(), String> {
        let part = MeshPart {
            kind: PartKind::CopperTop,
            name: "copper".into(),
            component: None,
            family: None,
            height_source: None,
            model: None,
            color: None,
            prototype: None,
            instance: None,
            materials: vec![],
            authored_colors: vec![],
            positions: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]],
            indices: vec![0, 1, 2],
        };
        let mesh = BoardMesh {
            parts: vec![part],
            warnings: vec![],
        };
        let look = Look {
            gold: false,
            edge: [180, 150, 90],
            selected: None,
            ss: 1,
            mask: MASK_SRGB,
            silk: SILK_SRGB,
            show_mask: true,
        };
        let count_from = |pitch: f64| -> usize {
            let view = View3d {
                yaw: -FRAC_PI_2,
                pitch,
                dist: 30.0,
                target: [5.0, 5.0, 0.0],
                ..View3d::default()
            };
            tin_pixels(&render(
                &mesh,
                &view.basis(),
                120,
                120,
                &look,
                ViewOutline::default(),
            ))
        };
        let above = count_from(1.5);
        let below = count_from(-1.5);
        assert!(
            above > 100,
            "the upward copper face should paint tin from above: {above} pixels"
        );
        assert!(
            below < above / 4,
            "the back face should not dominate from below: {below} vs {above}"
        );
        Ok(())
    }

    /// Per-render note of which rayon workers ran a band or row.
    ///
    /// A worker that starts a piece of work waits there until a second worker has started one.
    /// Parallel code always meets, however slow the machine; serial code runs out of time.
    #[cfg(not(target_arch = "wasm32"))]
    struct ParallelWitness {
        started: pcbcraft_clock::Instant,
        wrong_pool: AtomicBool,
        worker_bits: AtomicUsize,
    }

    #[cfg(not(target_arch = "wasm32"))]
    impl ParallelWitness {
        fn new() -> Self {
            Self {
                started: pcbcraft_clock::instant_now(),
                wrong_pool: AtomicBool::new(false),
                worker_bits: AtomicUsize::new(0),
            }
        }

        fn record(&self, cap: usize) {
            if rayon::current_num_threads() != cap {
                self.wrong_pool.store(true, Ordering::Relaxed);
            }
            if let Some(i) = rayon::current_thread_index()
                && i < usize::BITS as usize
            {
                self.worker_bits.fetch_or(1usize << i, Ordering::Relaxed);
            }
            while self.workers() < 2 && self.started.elapsed() < std::time::Duration::from_secs(20)
            {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }

        fn workers(&self) -> u32 {
            self.worker_bits.load(Ordering::Relaxed).count_ones()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pool(threads: usize) -> Result<rayon::ThreadPool, String> {
        rayon::ThreadPoolBuilder::new()
            .num_threads(threads)
            .build()
            .map_err(|e| e.to_string())
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn depth_bands_and_shade_rows_run_at_the_same_time() -> Result<(), String> {
        let cap = 4;
        let depth_wit = Arc::new(ParallelWitness::new());
        // Enough rows that a four-thread pool spreads depth bands; 8 rows can finish on one worker.
        let (sw, sh) = (8usize, 64usize);
        let pixels = sw * sh;
        let (mut depth, mut ids, mut flags) =
            (vec![0.0f32; pixels], vec![0u32; pixels], vec![0u8; pixels]);
        let on_band = {
            let depth_wit = Arc::clone(&depth_wit);
            move || depth_wit.record(cap)
        };
        pool(cap)?.install(|| {
            draw_depth_parallel(&[], sw, cap, &mut depth, &mut ids, &mut flags, &on_band);
        });
        assert!(
            !depth_wit.wrong_pool.load(Ordering::Relaxed),
            "depth bands did not run on the capped pool"
        );
        assert!(depth_wit.workers() >= 2, "depth bands used only one worker");

        let shade_wit = Arc::new(ParallelWitness::new());
        // Enough rows that a four-thread pool spreads shade work; 8 rows can finish on one worker.
        let (sw, sh) = (16usize, 128usize);
        let pixels = sw * sh;
        let shadow = vec![0u8; pixels];
        let rig_at = [0.0f32, 0.0, 1.0];
        let rig = Rig {
            key: rig_at,
            fill: rig_at,
            rim: rig_at,
            bounce: rig_at,
            up: rig_at,
            eye: rig_at,
        };
        let ids = vec![0u32; pixels];
        let flags = vec![0u8; pixels];
        let shade = Shade {
            w: sw,
            h: sh,
            ss: 1,
            sw,
            sh,
            right: rig_at,
            up: rig_at,
            fwd: rig_at,
            ids: &ids,
            flags: &flags,
            shadow: &shadow,
            board_shadow: &shadow,
            rig: &rig,
            slot: &[],
            lit: &[],
        };
        let mut out = vec![egui::Color32::BLACK; pixels];
        let on_row = {
            let shade_wit = Arc::clone(&shade_wit);
            move || shade_wit.record(cap)
        };
        pool(cap)?.install(|| shade.parallel(&mut out, &on_row));
        assert!(
            !shade_wit.wrong_pool.load(Ordering::Relaxed),
            "shade rows did not run on the capped pool"
        );
        assert!(shade_wit.workers() >= 2, "shade rows used only one worker");
        Ok(())
    }

    #[test]
    #[cfg(not(target_arch = "wasm32"))]
    fn a_flat_colour_is_carried_between_rows_at_any_thread_count() -> Result<(), String> {
        let mut project = Project::default();
        project.board.width = 600.0;
        project.board.height = 600.0;
        let mesh = board_mesh(&project, MeshLayers::default())?;
        // Close above the middle of a large board: one mask face fills whole rows.
        let basis = View3d {
            pitch: std::f64::consts::FRAC_PI_2 - 0.02,
            dist: 8.0,
            target: [300.0, 300.0, 0.0],
            ..View3d::default()
        }
        .basis();
        let look = Look {
            gold: false,
            edge: [180, 150, 90],
            selected: None,
            ss: 1,
            mask: MASK_SRGB,
            silk: SILK_SRGB,
            show_mask: true,
        };
        let draw = || render(&mesh, &basis, 320, 120, &look, ViewOutline::default());
        let one = pool(1)?.install(draw);
        let four = pool(4)?.install(draw);
        assert!(
            one.pixels == four.pixels,
            "rows shaded apart must repeat the flat colour of the row above"
        );
        Ok(())
    }

    fn board_slab_normal_z(
        mesh: &BoardMesh,
        basis: &Basis,
        view: DepthView,
    ) -> Result<Vec<f32>, String> {
        let scene = prepare(
            mesh, basis, view.sw, view.sh, view.focal, view.cx, view.cy, view.ss,
        );
        let parts: Vec<&MeshPart> = mesh.parts.iter().collect();
        let part_index = part_index_map(&parts);
        let table = plan_depth(&scene, &part_index, basis, view, |_| {});
        Ok(table
            .iter()
            .filter(|(part, _)| parts[*part].kind == PartKind::Board)
            .map(|(_, normal)| normal[2])
            .collect())
    }

    fn slab_test_view() -> DepthView {
        DepthView {
            sw: 128,
            sh: 128,
            focal: 64.0 / FOV_TAN,
            cx: 64.0,
            cy: 64.0,
            ss: 1,
        }
    }

    #[test]
    fn the_far_face_of_the_board_slab_is_not_planned() -> Result<(), String> {
        let mesh = board_mesh(&Project::default(), MeshLayers::default())?;
        // Looking up at the underside: same path as [`render`], which plans then rasterises.
        let basis = View3d {
            pitch: -1.45,
            dist: 80.0,
            ..View3d::default()
        }
        .basis();
        let slab = board_slab_normal_z(&mesh, &basis, slab_test_view())?;
        assert!(slab.iter().any(|z| *z < -0.9), "the underside is drawn");
        assert!(
            !slab.iter().any(|z| *z > 0.9),
            "the top of a closed slab cannot be seen from below"
        );
        Ok(())
    }

    #[test]
    fn the_near_face_of_the_board_slab_is_planned_from_above() -> Result<(), String> {
        let mesh = board_mesh(&Project::default(), MeshLayers::default())?;
        let basis = View3d {
            pitch: 1.45,
            dist: 80.0,
            ..View3d::default()
        }
        .basis();
        let slab = board_slab_normal_z(&mesh, &basis, slab_test_view())?;
        assert!(slab.iter().any(|z| *z > 0.9), "the top is drawn from above");
        assert!(
            !slab.iter().any(|z| *z < -0.9),
            "the underside of a closed slab cannot be seen from above"
        );
        Ok(())
    }

    #[test]
    fn the_edge_colour_comes_from_the_theme_token_in_both_themes() -> Result<(), String> {
        use pcbcraft_doc::Project;
        use pcbcraft_io::{MeshLayers, board_carved_outline_rings, board_mesh};
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        let mesh = board_mesh(&project, MeshLayers::default())?;
        let thickness = project.board.thickness;
        let outline_rings = board_carved_outline_rings(&project)?;
        let outline_band = merge_outline_bands(&outline_rings, thickness);
        let mut view = crate::board3d::View3d {
            mesh: Some((1, mesh)),
            outline_band,
            outline_rings,
            ..crate::board3d::View3d::default()
        };
        view.fit();
        let basis = view.basis();
        let (_, mesh) = view.mesh.as_ref().ok_or("mesh")?;
        let render_with = |edge: [u8; 3]| {
            render(
                mesh,
                &basis,
                200,
                160,
                &Look {
                    gold: false,
                    edge,
                    selected: None,
                    ss: 1,
                    mask: MASK_SRGB,
                    silk: SILK_SRGB,
                    show_mask: true,
                },
                ViewOutline {
                    band: view.outline_band.as_ref(),
                    top_rings: &view.outline_rings,
                    thickness,
                },
            )
        };
        for dark in [true, false] {
            let canvas = if dark {
                crate::theme::CanvasColors::DARK
            } else {
                crate::theme::CanvasColors::LIGHT
            };
            let edge = [
                canvas.board_edge.r(),
                canvas.board_edge.g(),
                canvas.board_edge.b(),
            ];
            let other = [
                edge[0].wrapping_add(80),
                edge[1].wrapping_add(40),
                edge[2].wrapping_add(20),
            ];
            let a = render_with(edge);
            let b = render_with(other);
            let changed = a
                .pixels
                .iter()
                .zip(b.pixels.iter())
                .filter(|(left, right)| left != right)
                .count();
            assert!(
                changed > 40,
                "the outline band should paint edge pixels that follow the theme token"
            );
        }
        Ok(())
    }

    #[test]
    fn the_backdrop_soft_shadow_darkens_pixels_beside_the_board() -> Result<(), String> {
        use pcbcraft_doc::Project;
        use pcbcraft_io::{MeshLayers, board_carved_outline_rings, board_mesh};
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        let mesh = board_mesh(&project, MeshLayers::default())?;
        let thickness = project.board.thickness;
        let outline_rings = board_carved_outline_rings(&project)?;
        let outline_band = merge_outline_bands(&outline_rings, thickness);
        let mut view = crate::board3d::View3d {
            mesh: Some((1, mesh)),
            outline_band,
            outline_rings: outline_rings.clone(),
            ..crate::board3d::View3d::default()
        };
        view.fit();
        let basis = view.basis();
        let (_, mesh) = view.mesh.as_ref().ok_or("mesh")?;
        let look = Look {
            gold: false,
            edge: [180, 150, 90],
            selected: None,
            ss: 1,
            mask: MASK_SRGB,
            silk: SILK_SRGB,
            show_mask: true,
        };
        let full = render(
            mesh,
            &basis,
            200,
            160,
            &look,
            ViewOutline {
                band: view.outline_band.as_ref(),
                top_rings: &outline_rings,
                thickness,
            },
        );
        let none = render(
            mesh,
            &basis,
            200,
            160,
            &look,
            ViewOutline {
                band: view.outline_band.as_ref(),
                top_rings: &[],
                thickness,
            },
        );
        let gain = crate::board3d::backdrop_shadow_luminance_gain(&full, &none);
        assert!(
            gain > 3,
            "a backdrop pixel beside the board should darken when the soft shadow is on"
        );
        Ok(())
    }

    #[test]
    fn the_soft_shadow_does_not_fill_the_gap_of_a_concave_outline() {
        let mut map = vec![0u8; 100 * 100];
        let u = [
            (10.0, 10.0),
            (90.0, 10.0),
            (90.0, 50.0),
            (60.0, 50.0),
            (60.0, 30.0),
            (40.0, 30.0),
            (40.0, 50.0),
            (10.0, 50.0),
        ];
        fill_polygon(&mut map, 100, 100, &u, 100);
        assert_eq!(
            map[40 * 100 + 50],
            0,
            "a pixel in the mouth of a U outline should stay outside the shadow fill"
        );
        assert!(
            map.iter().any(|value| *value > 0),
            "the shadow fill should cover part of the backdrop"
        );
    }

    #[test]
    fn the_outline_band_faces_outward_on_a_rectangle() -> Result<(), String> {
        use pcbcraft_doc::Project;
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        let ring = pcbcraft_io::board_outer_ring(&project).ok_or("board outline")?;
        let thickness = project.board.thickness;
        let band = outline_edge_band_from_ring(&ring, thickness);
        let mut cx = 0.0;
        let mut cy = 0.0;
        for p in &ring {
            cx += p.x;
            cy += p.y;
        }
        cx /= ring.len() as f64;
        cy /= ring.len() as f64;
        for tri in band.indices.as_chunks::<3>().0 {
            let a = band.positions[tri[0] as usize];
            let b = band.positions[tri[1] as usize];
            let c = band.positions[tri[2] as usize];
            let e1 = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let e2 = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let mut nrm = [
                e1[1] * e2[2] - e1[2] * e2[1],
                e1[2] * e2[0] - e1[0] * e2[2],
                e1[0] * e2[1] - e1[1] * e2[0],
            ];
            let len = (nrm[0] * nrm[0] + nrm[1] * nrm[1] + nrm[2] * nrm[2]).sqrt();
            if len < 1e-12 {
                return Err("band triangle has no normal".into());
            }
            nrm = [nrm[0] / len, nrm[1] / len, nrm[2] / len];
            let at_top = |z: f64| (z - thickness).abs() < 1e-6;
            let at_bottom = |z: f64| z.abs() < 1e-6;
            if at_top(a[2]) && at_top(b[2]) && at_top(c[2]) {
                assert!(nrm[2] > 0.7, "each top rim triangle should face up");
            } else if at_bottom(a[2]) && at_bottom(b[2]) && at_bottom(c[2]) {
                assert!(nrm[2] < -0.7, "each bottom rim triangle should face down");
            } else {
                let mid_x = (a[0] + b[0] + c[0]) / 3.0;
                let mid_y = (a[1] + b[1] + c[1]) / 3.0;
                let facing = nrm[0] * (mid_x - cx) + nrm[1] * (mid_y - cy);
                assert!(
                    facing > 0.0 && nrm[2].abs() < 0.5,
                    "each side wall should face away from the board centre"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn the_view_outline_band_follows_every_side_of_a_notched_outline() -> Result<(), String> {
        use pcbcraft_doc::Project;
        use pcbcraft_geom::Point;
        let mut project = Project::default();
        project.board.outline = Some(vec![
            Point::new(0.0, 0.0),
            Point::new(40.0, 0.0),
            Point::new(40.0, 12.0),
            Point::new(28.0, 12.0),
            Point::new(28.0, 30.0),
            Point::new(0.0, 30.0),
        ]);
        let ring = pcbcraft_io::board_outer_ring(&project).ok_or("board outline")?;
        let band = outline_edge_band_from_ring(&ring, project.board.thickness);
        assert_eq!(
            band.indices.len() / 6,
            ring.len() * 3,
            "each outer segment gets a side wall and top and bottom rims"
        );
        Ok(())
    }

    #[test]
    fn the_view_outline_band_runs_only_along_the_outer_ring() -> Result<(), String> {
        use pcbcraft_doc::{Cutout, Project};
        use pcbcraft_geom::Point;
        use pcbcraft_io::board_carved_outline_rings;
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        project
            .board
            .cutouts
            .push(Cutout::circle(1, Point::new(20.0, 15.0), 4.0));
        let rings = board_carved_outline_rings(&project)?;
        assert_eq!(
            rings.len(),
            1,
            "only the outer carved surface should produce a band ring"
        );
        let band = merge_outline_bands(&rings, project.board.thickness).ok_or("gold band")?;
        let outer_edges = 4;
        assert_eq!(
            band.indices.len() / 6,
            outer_edges * 3,
            "only the rectangular outer rim gets the gold band, not hole rims"
        );
        Ok(())
    }

    /// Furthest in-plane distance from a band vertex to the outline ring it wraps.
    fn max_in_plane_band_offset(ring: &[Point], band: &MeshPart) -> f64 {
        let mut worst = 0.0f64;
        for pos in &band.positions {
            let (px, py) = (pos[0], pos[1]);
            let mut best = f64::INFINITY;
            let n = ring.len();
            for i in 0..n {
                let a = ring[i];
                let b = ring[(i + 1) % n];
                best = best.min(((px - a.x).powi(2) + (py - a.y).powi(2)).sqrt());
                let dx = b.x - a.x;
                let dy = b.y - a.y;
                let len2 = dx * dx + dy * dy;
                if len2 < 1e-18 {
                    continue;
                }
                let t = ((px - a.x) * dx + (py - a.y) * dy) / len2;
                let t = t.clamp(0.0, 1.0);
                let qx = a.x + t * dx;
                let qy = a.y + t * dy;
                best = best.min(((px - qx).powi(2) + (py - qy).powi(2)).sqrt());
            }
            worst = worst.max(best);
        }
        worst
    }

    fn miter_dot_at_vertex(ring: &[Point], i: usize) -> Option<f64> {
        let n = ring.len();
        let prev = ring[(i + n - 1) % n];
        let curr = ring[i];
        let next = ring[(i + 1) % n];
        let (n1x, n1y) = segment_outward(prev, curr)?;
        let (n2x, n2y) = segment_outward(curr, next)?;
        let mx = n1x + n2x;
        let my = n1y + n2y;
        let ml = (mx * mx + my * my).sqrt();
        let (nx, ny) = if ml < 1e-12 {
            (n1x, n1y)
        } else {
            (mx / ml, my / ml)
        };
        Some(nx * n1x + ny * n1y)
    }

    fn expected_miter_scale(dot: f64, distance: f64) -> f64 {
        let max = distance * EDGE_BAND_MITER_MAX_SCALE;
        if dot > 1e-12 {
            (distance / dot).min(max)
        } else {
            max
        }
    }

    fn offset_length_at(ring: &[Point], off: &[[f64; 2]], i: usize) -> f64 {
        let curr = &ring[i];
        let dx = off[i][0] - curr.x;
        let dy = off[i][1] - curr.y;
        (dx * dx + dy * dy).sqrt()
    }

    #[test]
    fn a_sixty_degree_corner_reaches_near_twice_the_offset_distance() -> Result<(), String> {
        use pcbcraft_geom::Point;
        // Counter-clockwise triangle with base angles just above 60 degrees (apex slightly under).
        let ring = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(5.0, 8.6605),
        ];
        let distance = 1.0;
        let off = offset_vertices_outward(&ring, distance);
        assert_eq!(off.len(), ring.len());
        let max_scale = EDGE_BAND_MITER_MAX_SCALE;
        let limit_dot = 0.5;
        let limit_idx = (0..ring.len())
            .find(|&i| miter_dot_at_vertex(&ring, i).is_some_and(|dot| dot >= limit_dot));
        let i = limit_idx.ok_or("a corner with dot at or above 0.5")?;
        let curr = &ring[i];
        let pt = &off[i];
        let dx = pt[0] - curr.x;
        let dy = pt[1] - curr.y;
        let len = (dx * dx + dy * dy).sqrt();
        let expected = distance * max_scale;
        assert!(
            (len - expected).abs() < 1e-3,
            "corner {i}: offset {len} should be near {expected} when dot is at least {limit_dot}"
        );
        for (j, pt) in off.iter().enumerate() {
            let curr = &ring[j];
            let dx = pt[0] - curr.x;
            let dy = pt[1] - curr.y;
            let len = (dx * dx + dy * dy).sqrt();
            assert!(
                len <= distance * max_scale + 1e-9,
                "vertex {j}: offset {len} exceeds {max_scale} times the distance"
            );
        }
        Ok(())
    }

    fn hairpin_ring_with_tip_at(tip_x: f64, return_y: f64) -> Vec<Point> {
        use pcbcraft_geom::Point;
        vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(tip_x, 0.0),
            Point::new(10.0, return_y),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ]
    }

    #[test]
    fn full_reversal_vertex_offset_is_twice_distance() -> Result<(), String> {
        let ring = hairpin_ring_with_tip_at(20.0, 0.0);
        let distance = 1.0;
        let tip = 2usize;
        let off = offset_vertices_outward(&ring, distance);
        assert_eq!(off.len(), ring.len());
        let ml = {
            let prev = ring[(tip + ring.len() - 1) % ring.len()];
            let curr = ring[tip];
            let next = ring[(tip + 1) % ring.len()];
            let (n1x, n1y) = segment_outward(prev, curr).ok_or("incoming normal")?;
            let (n2x, n2y) = segment_outward(curr, next).ok_or("outgoing normal")?;
            let mx = n1x + n2x;
            let my = n1y + n2y;
            (mx * mx + my * my).sqrt()
        };
        assert!(
            ml < 1e-12,
            "the hairpin tip should be an exact full reversal (ml {ml})"
        );
        let len = offset_length_at(&ring, &off, tip);
        let want = distance * EDGE_BAND_MITER_MAX_SCALE;
        assert!(
            (len - want).abs() < 1e-6,
            "tip offset length {len} should be {want}"
        );
        let curr = &ring[tip];
        let dx = off[tip][0] - curr.x;
        let dy = off[tip][1] - curr.y;
        assert!(
            dx.abs() < 1e-6 && (dy + want).abs() < 1e-6,
            "tip offset {:?} should lie along the incoming outward normal (0, -{want})",
            [dx, dy]
        );
        Ok(())
    }

    #[test]
    fn exact_reversal_matches_near_reversal_offset_length() -> Result<(), String> {
        let distance = 1.0;
        let tip = 2usize;
        let want = distance * EDGE_BAND_MITER_MAX_SCALE;
        let exact = hairpin_ring_with_tip_at(20.0, 0.0);
        // Return leg slightly off the outgoing axis so the tip is not another exact reversal.
        let near = hairpin_ring_with_tip_at(20.0, 1e-4);
        let off_exact = offset_vertices_outward(&exact, distance);
        let off_near = offset_vertices_outward(&near, distance);
        let len_exact = offset_length_at(&exact, &off_exact, tip);
        let len_near = offset_length_at(&near, &off_near, tip);
        assert!(
            (len_exact - want).abs() < 1e-6,
            "exact reversal offset {len_exact} should be {want}"
        );
        assert!(
            (len_near - want).abs() < 1e-6,
            "near reversal offset {len_near} should be {want}"
        );
        assert!(
            (len_exact - len_near).abs() < 0.02,
            "exact reversal offset {len_exact} should nearly match near reversal {len_near}"
        );
        Ok(())
    }

    #[test]
    fn sharp_corner_with_dot_below_half_offsets_two_times_distance_along_bisector() {
        use pcbcraft_geom::Point;
        let ring = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(0.0, 2.0),
        ];
        let distance = 1.0;
        let off = offset_vertices_outward(&ring, distance);
        let max_len = distance * EDGE_BAND_MITER_MAX_SCALE;
        let mut checked = false;
        for i in 0..ring.len() {
            let Some(dot) = miter_dot_at_vertex(&ring, i) else {
                continue;
            };
            if dot >= 0.5 {
                continue;
            }
            checked = true;
            let len = offset_length_at(&ring, &off, i);
            assert!(
                (len - max_len).abs() < 1e-6,
                "vertex {i} with dot {dot}: offset length {len} should be {max_len} along the bisector"
            );
        }
        assert!(
            checked,
            "the sharp corner ring should include a vertex with dot below 0.5"
        );
    }

    #[test]
    fn no_vertex_offset_exceeds_two_times_distance() {
        use pcbcraft_geom::Point;
        let rings = [
            vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
                Point::new(0.0, 10.0),
            ],
            vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(0.0, 2.0),
            ],
            vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(5.0, 8.6605),
            ],
        ];
        let distance = 1.0;
        let max_len = distance * EDGE_BAND_MITER_MAX_SCALE;
        for ring in rings {
            let off = offset_vertices_outward(&ring, distance);
            assert_eq!(off.len(), ring.len());
            for i in 0..ring.len() {
                let len = offset_length_at(&ring, &off, i);
                assert!(
                    len <= max_len + 1e-9,
                    "vertex {i}: offset {len} exceeds {max_len}"
                );
            }
        }
    }

    #[test]
    fn corners_just_above_and_below_sixty_degrees_have_nearly_same_offset_length()
    -> Result<(), String> {
        use pcbcraft_geom::Point;
        let distance = 1.0;
        let max_scale = EDGE_BAND_MITER_MAX_SCALE;
        // Apex height tweaks base corners from just below to just above dot 0.5 (60 degree threshold).
        let below = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(5.0, 8.55),
        ];
        let above = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(5.0, 8.77),
        ];
        let off_below = offset_vertices_outward(&below, distance);
        let off_above = offset_vertices_outward(&above, distance);
        let i_below = (0..below.len())
            .find(|&i| miter_dot_at_vertex(&below, i).is_some_and(|dot| dot < 0.5))
            .ok_or("a base corner with dot below 0.5")?;
        let i_above = (0..above.len())
            .find(|&i| miter_dot_at_vertex(&above, i).is_some_and(|dot| dot >= 0.5))
            .ok_or("a base corner with dot at or above 0.5")?;
        let len_below = offset_length_at(&below, &off_below, i_below);
        let len_above = offset_length_at(&above, &off_above, i_above);
        let cap = distance * max_scale;
        assert!(
            (len_below - cap).abs() < 1e-2,
            "sharp corner offset {len_below} should be near the {max_scale} times cap"
        );
        assert!(
            (len_above - cap).abs() < 1e-2,
            "near-threshold corner offset {len_above} should be near the {max_scale} times cap"
        );
        assert!(
            (len_below - len_above).abs() < 0.05,
            "offsets {len_below} and {len_above} should nearly match across the 60 degree threshold"
        );
        Ok(())
    }

    #[test]
    fn scale_divides_by_dot_when_dot_at_least_half() -> Result<(), String> {
        use pcbcraft_geom::Point;
        let ring = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let distance = 1.0;
        let off = offset_vertices_outward(&ring, distance);
        for i in 0..ring.len() {
            let dot = miter_dot_at_vertex(&ring, i)
                .ok_or_else(|| format!("rectangle corner {i} should have normals"))?;
            assert!(
                dot >= 0.5,
                "rectangle corner {i} should have dot at least 0.5 for this test"
            );
            let curr = &ring[i];
            let dx = off[i][0] - curr.x;
            let dy = off[i][1] - curr.y;
            let len = (dx * dx + dy * dy).sqrt();
            let want = expected_miter_scale(dot, distance);
            assert!(
                (len - want).abs() < 1e-6,
                "vertex {i} with dot {dot}: offset length {len} should be {want}"
            );
        }
        Ok(())
    }

    #[test]
    fn outline_edge_band_tests_still_pass() -> Result<(), String> {
        use pcbcraft_doc::Project;
        let mut project = Project::default();
        project.board.width = 40.0;
        project.board.height = 30.0;
        let ring = pcbcraft_io::board_outer_ring(&project).ok_or("board outline")?;
        let band = outline_edge_band_from_ring(&ring, project.board.thickness);
        assert!(
            !band.positions.is_empty() && !band.indices.is_empty(),
            "the view outline band should still mesh a default board"
        );
        Ok(())
    }
    #[test]
    fn offset_vertices_outward_behaviour_unchanged() {
        use pcbcraft_geom::Point;
        let ring = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
        ];
        let off = offset_vertices_outward(&ring, 1.0);
        let expect = [[-1.0, -1.0], [11.0, -1.0], [11.0, 11.0], [-1.0, 11.0]];
        assert_eq!(off.len(), expect.len());
        for (got, want) in off.iter().zip(expect.iter()) {
            assert!(
                (got[0] - want[0]).abs() < 1e-9 && (got[1] - want[1]).abs() < 1e-9,
                "got {:?}, want {:?}",
                got,
                want
            );
        }
    }

    #[test]
    fn the_edge_band_offset_stays_near_sharp_corners_and_carved_mouths() -> Result<(), String> {
        use pcbcraft_doc::Project;
        use pcbcraft_geom::Point;

        let acute = {
            let mut project = Project::default();
            project.board.outline = Some(vec![
                Point::new(0.0, 0.0),
                Point::new(50.0, 0.0),
                Point::new(49.0, 3.0),
                Point::new(25.0, 28.0),
                Point::new(1.0, 3.0),
            ]);
            let ring = pcbcraft_io::board_outer_ring(&project).ok_or("acute outline")?;
            let band = outline_edge_band_from_ring(&ring, project.board.thickness);
            (ring, band)
        };
        let carved = {
            let mut project = Project::default();
            project.board.outline = Some(vec![
                Point::new(0.0, 0.0),
                Point::new(40.0, 0.0),
                Point::new(40.0, 14.0),
                Point::new(26.0, 14.0),
                Point::new(26.0, 20.0),
                Point::new(14.0, 20.0),
                Point::new(14.0, 14.0),
                Point::new(0.0, 14.0),
            ]);
            let ring = pcbcraft_io::board_outer_ring(&project).ok_or("carved mouth outline")?;
            let band = outline_edge_band_from_ring(&ring, project.board.thickness);
            (ring, band)
        };
        let cap = EDGE_RIM_MM * EDGE_BAND_MITER_MAX_SCALE + 0.05;
        for (label, (ring, band)) in [("acute tip", acute), ("carved mouth", carved)] {
            let spread = max_in_plane_band_offset(&ring, &band);
            assert!(
                spread <= cap,
                "the {label} band should stay within {cap:.2} mm of the ring, got {spread:.2} mm"
            );
        }
        Ok(())
    }

    #[test]
    fn the_view_outline_ring_follows_a_cutout_that_crosses_the_board_edge() -> Result<(), String> {
        use pcbcraft_doc::{Cutout, Project};
        use pcbcraft_geom::Point;
        use pcbcraft_io::board_carved_outline_rings;
        let mut project = Project::default();
        project.board.outline = Some(
            [
                (0.0, 0.0),
                (40.0, 0.0),
                (40.0, 20.0),
                (20.0, 20.0),
                (20.0, 30.0),
                (0.0, 30.0),
            ]
            .map(|(x, y)| Point::new(x, y))
            .to_vec(),
        );
        project
            .board
            .cutouts
            .push(Cutout::circle(1, Point::new(20.0, 25.0), 3.0));
        let rings = board_carved_outline_rings(&project)?;
        let ring = rings.first().ok_or("carved outline")?;
        assert!(
            ring.len() > 4,
            "a cut-out that notches the edge adds vertices to the outer ring"
        );
        let band = outline_edge_band_from_ring(ring, project.board.thickness);
        assert_eq!(
            band.indices.len() / 6,
            ring.len() * 3,
            "the band follows every segment of the carved outer ring"
        );
        Ok(())
    }

    #[test]
    fn an_assembly_mark_stands_out_from_gold_and_tin_copper() {
        let colour = |c: [u8; 3]| egui::Color32::from_rgb(c[0], c[1], c[2]);
        for copper in [GOLD_SRGB, TIN_SRGB] {
            let ratio = crate::contrast::contrast_ratio(colour(MARK_SRGB), colour(copper));
            assert!(ratio >= 3.0, "contrast against {copper:?} is {ratio:.2}");
        }
    }
}
