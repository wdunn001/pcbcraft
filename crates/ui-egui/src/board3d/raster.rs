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
//! - crates/ui-egui/src/board3d.rs (`Basis`, `flip`)
//!
//! # Do not
//! - Use the GPU or any thread; it runs in headless tests and the browser build.
use super::scene::{Drawable, TriSlice, box_corners, box_indices, prepare};
use super::{Basis, FOV_TAN, NEAR, V, cross, dot, flip, sub, unit};
use pcbcraft_geom::Point;
use pcbcraft_io::{BoardMesh, MeshPart, PartKind, apply_matrix};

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
/// Cap miter extension so sharp corners and carved mouths cannot throw vertices far off the board.
const EDGE_BAND_MITER_LIMIT: f64 = 3.0;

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
        let (nx, ny) = if ml < 1e-12 {
            (n1x, n1y)
        } else {
            (mx / ml, my / ml)
        };
        let dot = nx * n1x + ny * n1y;
        let raw = if dot.abs() < 1e-9 {
            distance
        } else {
            distance / dot
        };
        let scale = if dot < 0.5 {
            distance
        } else {
            raw.min(distance * EDGE_BAND_MITER_LIMIT)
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

    let mut table: Vec<(usize, F3)> = Vec::new();
    let edge_part = outline.band.filter(|p| !p.indices.is_empty());
    let mut part_list: Vec<&MeshPart> = mesh.parts.iter().collect();
    if let Some(edge) = &edge_part {
        part_list.push(edge);
    }
    let mut scene = prepare(mesh, basis, sw, sh, focal, cx, cy, ss);
    if let Some(edge) = &edge_part {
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
        let Some(pi) = part_list.iter().position(|p| std::ptr::eq(*p, part)) else {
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
                let world = flip(*p);
                let rel = sub(world, basis.eye);
                let z = dot(rel, basis.fwd);
                (z > NEAR).then(|| {
                    let x = dot(rel, basis.right);
                    let y = dot(rel, basis.up);
                    (cx + x / z * focal, cy - y / z * focal, 1.0 / z, world)
                })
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
                // Closed solids wound outward before the mirror: the far side is never seen.
                if facing >= 0.0 {
                    continue;
                }
                n = [-n[0], -n[1], -n[2]];
            } else if facing < 0.0 {
                n = [-n[0], -n[1], -n[2]];
            }
            let nf = v3(n);
            let id = table.len() as u32 + 1;
            table.push((pi, nf));
            // Depth is linear in screen space once taken as 1/z: a plane.
            let dx = ((b.2 - a.2) * (c.1 - a.1) - (c.2 - a.2) * (b.1 - a.1)) / area;
            let dy = ((c.2 - a.2) * (b.0 - a.0) - (b.2 - a.2) * (c.0 - a.0)) / area;
            let edges = [(a, b), (b, c), (c, a)];
            for py in y0..=y1 {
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
                let first = ((xl - 0.5).ceil().max(x0 as f64)) as usize;
                let last = ((xr - 0.5).floor().min(x1 as f64)) as usize;
                if (xr - 0.5).floor() < first as f64 {
                    continue;
                }
                let row = py * sw;
                for px in first..=last {
                    let iz = (a.2 + dx * (px as f64 + 0.5 - a.0) + dy * (fy - a.1)) as f32;
                    let at = row + px;
                    if iz > depth[at] {
                        let old = flags[at];
                        // Ink never lies over an exposed pad: the mask opening clips it.
                        if is_silk && old & F_COPPER != 0 {
                            continue;
                        }
                        // Copper no deeper than the mask is thick shows through it.
                        let covers = is_mask
                            && old & F_COPPER != 0
                            && depth[at] > 0.0
                            && (1.0 / depth[at] as f64 - 1.0 / iz as f64) < 0.08;
                        depth[at] = iz;
                        ids[at] = id;
                        flags[at] = if is_copper {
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
    }

    // Lit triangles are made on first use: most of the table is never visible.
    let mut slot = vec![0u32; table.len()];
    let mut lit: Vec<Tri> = Vec::new();
    let shadow = contact_shadow(mesh, basis, w, h);
    let board_shadow = board_drop_shadow(basis, &rig, w, h, outline.top_rings, outline.thickness);
    // Shade: one pass over the samples, averaged into pixels in linear light.
    let tan = FOV_TAN as f32;
    let (right, up, fwd) = (v3(basis.right), v3(basis.up), v3(basis.fwd));
    let mut out = Vec::with_capacity(w * h);
    let mut flat: Option<(u32, u8, egui::Color32)> = None;
    let inv = 1.0 / (ss * ss) as f32;
    let (fw, fh) = (w as f32, h as f32);
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            // Inside a face every sample of the pixel is the same triangle: shade once.
            let first = (y * ss) * sw + x * ss;
            let uniform = ss > 1
                && (0..ss).all(|dy| {
                    (0..ss).all(|dx| {
                        let at = (y * ss + dy) * sw + x * ss + dx;
                        ids[at] == ids[first] && flags[at] == flags[first]
                    })
                });
            // A flat, shadow-free run of one triangle repeats its last pixel.
            let id0 = ids[first];
            if (uniform || ss == 1)
                && id0 != 0
                && let Some((pid, pfl, px)) = flat
                && pid == id0
                && pfl == flags[first]
                && shadow[y * w + x] == 0
            {
                out.push(px);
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
                    let id = ids[at] as usize;
                    let c = if id == 0 {
                        let mut c = backdrop(x as f32 / fw, y as f32 / fh);
                        let dark = board_shadow[y * w + x];
                        if dark > 0 {
                            c = scale3(c, 1.0 - f32::from(dark) / 255.0);
                        }
                        c
                    } else {
                        if slot[id - 1] == 0 {
                            let (pi, nf) = table[id - 1];
                            lit.push(make_tri(part_list[pi], nf, look, &mats, &rig));
                            slot[id - 1] = lit.len() as u32;
                        }
                        let t = &lit[slot[id - 1] as usize - 1];
                        let mut c = if flags[at] & F_COVERED != 0 {
                            t.covered
                        } else {
                            t.diffuse
                        };
                        if t.ground {
                            let dark = shadow[y * w + x];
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
                            let env = rig.environment(r, k);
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
            flat = None;
            if (uniform || ss == 1) && id0 != 0 && shadow[y * w + x] == 0 {
                let at = slot[id0 as usize - 1] as usize;
                if at > 0 && !lit[at - 1].shiny {
                    flat = Some((id0, flags[first], colour));
                }
            }
            out.push(colour);
        }
    }
    egui::ColorImage::new([w, h], out)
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
        let world = flip(p);
        let rel = sub(world, basis.eye);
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
        let world = flip(p);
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
        let cap = EDGE_RIM_MM * EDGE_BAND_MITER_LIMIT + 0.05;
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
