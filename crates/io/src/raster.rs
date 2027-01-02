//! Fabrication layer raster export (PNG, BMP, SVG).
//!
//! The module is pure: it reads shapes from `layers` and samples them into an
//! image at the requested dpi, optionally mirrored, inverted, with the board
//! outline and registration fiducials. Pixels are sampled once in
//! `rasterize_shapes`; the PNG, BMP and SVG writers only encode.
//!
//! # Rules
//! - Pixels and dpi are bounded (`MAX_PIXELS`, `MIN_DPI` to `MAX_DPI`); every
//!   entry point validates its options first and returns `Err`, never a panic.
//! - Output is deterministic: the same project and options give the same bytes.
//!
//! # Dependencies
//! - crates/io/src/layers.rs (`FabLayer`, `layer_shapes`)
use crate::layers::{
    FabLayer, Shape, ShapePolarity, drill_centers, fabrication_point, layer_shapes, profile_edge,
};
use image::{GrayImage, Luma, Rgb, RgbImage};
use pcbcraft_doc::Project;
use pcbcraft_geom::Point;

const MAX_PIXELS: u64 = 64_000_000;
const MIN_DPI: u32 = 300;
const MAX_DPI: u32 = 4800;

/// Bit depth or colour space of the encoded fabrication image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RasterDepth {
    /// 1-bit film output, thresholded on encode.
    Bits1,
    /// 8-bit greyscale.
    Grey8,
    /// 8-bit RGB preview.
    Rgba8,
}

/// The optical fiducial outline drawn by `draw_registration`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegMarkShape {
    /// Crosshair.
    Cross,
    /// Concentric rings.
    Ring,
}

/// Optical fiducials placed at all four corners of the sheet at `inset_mm`.
///
/// # Rules
/// - `inset_mm` and `size_mm` are checked by `RasterOptions::validate`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RegistrationMarks {
    /// Distance from each sheet corner to the mark centre, in millimetres.
    pub inset_mm: f64,
    /// Mark diameter in millimetres.
    pub size_mm: f64,
    /// Crosshair or ring outline.
    pub shape: RegMarkShape,
}

/// A request for one fabrication image: which layer, at what dpi, mirrored,
/// inverted, with the outline and registration marks.
///
/// # Rules
/// - `validate` is the single gate; every entry point calls it before drawing.
///
/// # Dependencies
/// - crates/io/src/layers.rs (`FabLayer`)
#[derive(Clone, Debug, PartialEq)]
pub struct RasterOptions {
    /// The fabrication layer to draw.
    pub layer: FabLayer,
    /// Resolution in dots per inch.
    pub dpi: u32,
    /// Flip horizontally, for bottom-side film.
    pub mirror: bool,
    /// Swap ink and paper.
    pub invert: bool,
    /// Draw the board outline.
    pub outline: bool,
    /// Registration marks at the corners, when set.
    pub registration: Option<RegistrationMarks>,
    /// Drill centre mark diameter in mm, when set.
    pub drill_marks: Option<f64>,
    /// Clear margin around the board in mm.
    pub margin_mm: f64,
    /// PNG bit depth.
    pub depth: RasterDepth,
}

impl RasterOptions {
    /// Checks the raster settings against their limits.
    ///
    /// # Rules
    /// - `dpi` must be between 300 and 4800.
    /// - `margin_mm` must be between 0 and 50.
    /// - When `registration` is set, `inset_mm` is 0 to 20 and `size_mm` is
    ///   positive up to 50.
    /// - The finished image may not exceed 64 million pixels (checked in
    ///   `layer_raster`).
    pub fn validate(&self) -> Result<(), String> {
        if !(MIN_DPI..=MAX_DPI).contains(&self.dpi) {
            return Err(format!(
                "dpi must be between {MIN_DPI} and {MAX_DPI}, got {}",
                self.dpi
            ));
        }
        if !(0.0..=50.0).contains(&self.margin_mm) {
            return Err("margin_mm must be between 0 and 50".into());
        }
        if let Some(reg) = self.registration {
            if !(0.0..=20.0).contains(&reg.inset_mm) {
                return Err("registration inset_mm must be between 0 and 20".into());
            }
            if reg.size_mm <= 0.0 || reg.size_mm > 50.0 {
                return Err("registration size_mm is out of range".into());
            }
        }
        Ok(())
    }
}

/// The sampled image: 8-bit grey rows, or RGB rows for a colour preview.
#[derive(Clone, Debug, PartialEq)]
pub enum RasterPixels {
    /// Single-channel ink on paper, 0 dark through 255 clear.
    Grey(GrayImage),
    /// RGB preview rows at the same resolution.
    Rgba(RgbImage),
}

/// The sampled image plus its metadata (dpi, depth) for the PNG and BMP
/// encoders.
///
/// # Rules
/// - Ink is dark on light paper; `invert` is applied during sampling, not on
///   encode.
///
/// # Do not
/// - Recompute pixels after encoding; the encoders are read-only.
#[derive(Clone, Debug, PartialEq)]
pub struct Raster {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Dots per inch carried into PNG and BMP metadata.
    pub dpi: u32,
    /// How encoders should write `pixels`.
    pub depth: RasterDepth,
    /// Sampled ink, already mirrored or inverted per the request.
    pub pixels: RasterPixels,
}

/// Rasterize one fabrication layer of the project into a [`Raster`].
///
/// Resolves the layer's shapes through `layer_shapes`, then defers to
/// `rasterize_shapes` with the validated options.
///
/// # Rules
/// - `opts.validate()` runs first; an invalid request returns `Err` and builds
///   no image.
///
/// # Dependencies
/// - crates/io/src/layers.rs
pub fn layer_raster(p: &Project, opts: &RasterOptions) -> Result<Raster, String> {
    opts.validate()?;
    p.validate()?;
    let w_px = pixel_extent(p.board.width, opts.margin_mm, opts.dpi);
    let h_px = pixel_extent(p.board.height, opts.margin_mm, opts.dpi);
    let pixels = u64::from(w_px) * u64::from(h_px);
    if pixels > MAX_PIXELS {
        return Err(format!(
            "raster for a {:.0} by {:.0} mm board would be {w_px} by {h_px} ({pixels} pixels), above the 64 million pixel limit",
            p.board.width, p.board.height
        ));
    }
    let collected = layer_shapes(p, opts.layer)?;
    rasterize_shapes(p, &collected.shapes, opts)
}

/// Rasterize an already collected shape list with the same pipeline as
/// [`layer_raster`], so other artwork writers share the pixel path.
pub fn rasterize_shapes(
    p: &Project,
    shapes: &[Shape],
    opts: &RasterOptions,
) -> Result<Raster, String> {
    opts.validate()?;
    let w_px = pixel_extent(p.board.width, opts.margin_mm, opts.dpi);
    let h_px = pixel_extent(p.board.height, opts.margin_mm, opts.dpi);
    let mut grey = GrayImage::from_pixel(w_px, h_px, Luma([255]));
    if opts.outline {
        let edge = profile_edge(p);
        draw_stroke(
            &mut grey,
            &edge,
            0.12,
            true,
            opts,
            p,
            ShapePolarity::Positive,
        );
    }
    for shape in shapes {
        draw_shape(&mut grey, shape, opts, p);
    }
    if let Some(reg) = opts.registration {
        draw_registration(&mut grey, p, opts, reg);
    }
    if let Some(mark_mm) = opts.drill_marks {
        draw_drill_centre_marks(&mut grey, p, opts, mark_mm);
    }
    if opts.invert {
        for px in grey.pixels_mut() {
            px.0[0] = 255 - px.0[0];
        }
    }
    let pixels = match opts.depth {
        RasterDepth::Bits1 | RasterDepth::Grey8 => RasterPixels::Grey(grey),
        RasterDepth::Rgba8 => {
            let mut rgb = RgbImage::new(w_px, h_px);
            for (x, y, l) in grey.enumerate_pixels() {
                let v = l.0[0];
                rgb.put_pixel(x, y, Rgb([v, v, v]));
            }
            RasterPixels::Rgba(rgb)
        }
    };
    Ok(Raster {
        width: w_px,
        height: h_px,
        dpi: opts.dpi,
        depth: opts.depth,
        pixels,
    })
}

fn pixel_extent(extent_mm: f64, margin_mm: f64, dpi: u32) -> u32 {
    ((extent_mm + 2.0 * margin_mm) * f64::from(dpi) / 25.4)
        .ceil()
        .max(1.0) as u32
}

fn mm_to_px(mm: f64, dpi: u32, margin_mm: f64) -> f64 {
    (mm + margin_mm) * f64::from(dpi) / 25.4
}

fn fab_to_px(fab: Point, opts: &RasterOptions, width: u32, mirror: bool) -> Point {
    let mut x = mm_to_px(fab.x, opts.dpi, opts.margin_mm);
    let y = mm_to_px(fab.y, opts.dpi, opts.margin_mm);
    if mirror {
        x = f64::from(width.saturating_sub(1)) - x;
    }
    Point::new(x, y)
}

fn draw_shape(img: &mut GrayImage, shape: &Shape, opts: &RasterOptions, p: &Project) {
    match shape {
        Shape::Polygon(points, pol) => {
            let pts: Vec<Point> = points
                .iter()
                .map(|fab| fab_to_px(*fab, opts, img.width(), opts.mirror))
                .collect();
            fill_polygon_grey(img, &pts, ink(*pol));
        }
        Shape::EvenOddRegion(rings) => {
            let rings_px: Vec<Vec<Point>> = rings
                .iter()
                .map(|ring| {
                    ring.iter()
                        .map(|fab| fab_to_px(*fab, opts, img.width(), opts.mirror))
                        .collect()
                })
                .collect();
            fill_even_odd_grey(img, &rings_px, ink(ShapePolarity::Positive));
        }
        Shape::Disk(center, r, pol) => {
            let c = fab_to_px(*center, opts, img.width(), opts.mirror);
            let r_px = r * f64::from(opts.dpi) / 25.4;
            disk_grey(img, c, r_px, ink(*pol));
        }
        Shape::Stroke(points, width, closed, pol) => {
            draw_stroke(img, points, *width, *closed, opts, p, *pol);
        }
    }
}

fn ink(pol: ShapePolarity) -> u8 {
    match pol {
        ShapePolarity::Positive => 0,
        ShapePolarity::Negative => 255,
    }
}

fn draw_stroke(
    img: &mut GrayImage,
    fab_points: &[Point],
    width_mm: f64,
    closed: bool,
    opts: &RasterOptions,
    _p: &Project,
    pol: ShapePolarity,
) {
    let pts: Vec<Point> = fab_points
        .iter()
        .map(|fab| fab_to_px(*fab, opts, img.width(), opts.mirror))
        .collect();
    let radius = width_mm * f64::from(opts.dpi) / 25.4 / 2.0;
    let color = ink(pol);
    // A closed stroke joins its last point back to its first, whether or not
    // the ring repeats the first point itself.
    let count = pts.len();
    let segments = if closed && count > 2 {
        count
    } else {
        count.saturating_sub(1)
    };
    for i in 0..segments {
        let a = pts[i];
        let b = pts[(i + 1) % count];
        line_grey(img, a, b, radius.max(0.5), color);
    }
}

fn draw_drill_centre_marks(img: &mut GrayImage, p: &Project, opts: &RasterOptions, size_mm: f64) {
    if !(0.05..=10.0).contains(&size_mm) {
        return;
    }
    let half = size_mm * f64::from(opts.dpi) / 25.4 / 2.0;
    for center in drill_centers(p) {
        let c = fab_to_px(center, opts, img.width(), opts.mirror);
        line_grey(
            img,
            Point::new(c.x - half, c.y),
            Point::new(c.x + half, c.y),
            1.0,
            0,
        );
        line_grey(
            img,
            Point::new(c.x, c.y - half),
            Point::new(c.x, c.y + half),
            1.0,
            0,
        );
    }
}

fn draw_registration(
    img: &mut GrayImage,
    p: &Project,
    opts: &RasterOptions,
    reg: RegistrationMarks,
) {
    let w = p.board.width;
    let h = p.board.height;
    let inset = reg.inset_mm;
    let corners = [
        Point::new(inset, inset),
        Point::new(w - inset, inset),
        Point::new(w - inset, h - inset),
        Point::new(inset, h - inset),
    ];
    for corner in corners {
        let fab = fabrication_point(p, corner);
        let center = fab_to_px(fab, opts, img.width(), opts.mirror);
        match reg.shape {
            RegMarkShape::Cross => {
                let half = reg.size_mm * f64::from(opts.dpi) / 25.4 / 2.0;
                line_grey(
                    img,
                    Point::new(center.x - half, center.y),
                    Point::new(center.x + half, center.y),
                    1.0,
                    0,
                );
                line_grey(
                    img,
                    Point::new(center.x, center.y - half),
                    Point::new(center.x, center.y + half),
                    1.0,
                    0,
                );
            }
            RegMarkShape::Ring => {
                let r = reg.size_mm * f64::from(opts.dpi) / 25.4 / 2.0;
                disk_grey(img, center, r, 0);
                disk_grey(img, center, (r * 0.6).max(1.0), 255);
            }
        }
    }
}

fn disk_grey(image: &mut GrayImage, p: Point, r: f64, color: u8) {
    let radius = r.clamp(0.5, 8192.0);
    let w = image.width();
    let h = image.height();
    let left = (p.x - radius).max(0.0) as u32;
    let right = (p.x + radius).min(f64::from(w.saturating_sub(1))) as u32;
    let top = (p.y - radius).max(0.0) as u32;
    let bottom = (p.y + radius).min(f64::from(h.saturating_sub(1))) as u32;
    for x in left..=right {
        for y in top..=bottom {
            if Point::new(x as f64 + 0.5, y as f64 + 0.5).distance(p) <= radius {
                image.put_pixel(x, y, Luma([color]));
            }
        }
    }
}

fn line_grey(image: &mut GrayImage, a: Point, b: Point, r: f64, color: u8) {
    let radius = r.clamp(0.5, 8192.0);
    let w = image.width();
    let h = image.height();
    let left = (a.x.min(b.x) - radius).max(0.0) as u32;
    let right = (a.x.max(b.x) + radius).min(f64::from(w.saturating_sub(1))) as u32;
    let top = (a.y.min(b.y) - radius).max(0.0) as u32;
    let bottom = (a.y.max(b.y) + radius).min(f64::from(h.saturating_sub(1))) as u32;
    for x in left..=right {
        for y in top..=bottom {
            let pt = Point::new(x as f64 + 0.5, y as f64 + 0.5);
            if pcbcraft_geom::point_segment(pt, a, b) <= radius {
                image.put_pixel(x, y, Luma([color]));
            }
        }
    }
}

fn fill_even_odd_grey(image: &mut GrayImage, rings: &[Vec<Point>], color: u8) {
    if rings.iter().all(|ring| ring.len() < 3) {
        return;
    }
    let w = image.width();
    let h = image.height();
    let top = rings
        .iter()
        .flat_map(|ring| ring.iter())
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
        .max(0.0) as u32;
    let bottom = rings
        .iter()
        .flat_map(|ring| ring.iter())
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max)
        .min(f64::from(h.saturating_sub(1))) as u32;
    for y in top..=bottom {
        let row = f64::from(y) + 0.5;
        let mut crossings: Vec<f64> = vec![];
        for points in rings {
            if points.len() < 3 {
                continue;
            }
            for (index, a) in points.iter().enumerate() {
                let b = points[(index + 1) % points.len()];
                let a = *a;
                if (a.y > row) != (b.y > row) {
                    let dx = b.x - a.x;
                    if dx.abs() > 1e-12 || a.y != b.y {
                        crossings.push(a.x + (row - a.y) * dx / (b.y - a.y));
                    }
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let left = pair[0].max(0.0) as u32;
            let right = pair[1].min(f64::from(w.saturating_sub(1))) as u32;
            for x in left..=right {
                image.put_pixel(x, y, Luma([color]));
            }
        }
    }
}

fn fill_polygon_grey(image: &mut GrayImage, points: &[Point], color: u8) {
    if points.len() < 3 {
        return;
    }
    let w = image.width();
    let h = image.height();
    let top = points
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min)
        .max(0.0) as u32;
    let bottom = points
        .iter()
        .map(|p| p.y)
        .fold(f64::NEG_INFINITY, f64::max)
        .min(f64::from(h.saturating_sub(1))) as u32;
    for y in top..=bottom {
        let row = f64::from(y) + 0.5;
        let mut crossings: Vec<f64> = vec![];
        // A polygon is always closed: the last point joins back to the first,
        // whether or not the ring repeats its first point.
        for (index, a) in points.iter().enumerate() {
            let b = points[(index + 1) % points.len()];
            let a = *a;
            if (a.y > row) != (b.y > row) {
                let dx = b.x - a.x;
                if dx.abs() > 1e-12 || a.y != b.y {
                    crossings.push(a.x + (row - a.y) * dx / (b.y - a.y));
                }
            }
        }
        crossings.sort_by(f64::total_cmp);
        for pair in crossings.chunks(2) {
            if pair.len() < 2 {
                continue;
            }
            let left = pair[0].max(0.0) as u32;
            let right = pair[1].min(f64::from(w.saturating_sub(1))) as u32;
            for x in left..=right {
                image.put_pixel(x, y, Luma([color]));
            }
        }
    }
}

/// Encode a [`Raster`] as a PNG at the requested depth, carrying the dpi as
/// the pHYs chunk so downstream tools print at the right physical size.
///
/// # Rules
/// - `Bits1` thresholds the grey image on write; the sampled pixels stay 8-bit.
///
/// # Do not
/// - Drop the pHYs chunk; exposure tooling depends on it.
pub fn raster_png(r: &Raster) -> Result<Vec<u8>, String> {
    match &r.pixels {
        RasterPixels::Grey(img) => encode_grey_png(img, r.dpi, r.depth),
        RasterPixels::Rgba(img) => {
            let mut buf = std::io::Cursor::new(Vec::new());
            image::DynamicImage::ImageRgb8(img.clone())
                .write_to(&mut buf, image::ImageFormat::Png)
                .map_err(|e| e.to_string())?;
            Ok(buf.into_inner())
        }
    }
}

fn encode_grey_png(img: &GrayImage, dpi: u32, depth: RasterDepth) -> Result<Vec<u8>, String> {
    let (w, h) = (img.width(), img.height());
    let xppu = (f64::from(dpi) / 0.0254).round() as u32;
    match depth {
        RasterDepth::Bits1 => {
            let row_bytes = (w as usize).div_ceil(8);
            let mut packed = vec![0u8; row_bytes * h as usize];
            for y in 0..h {
                for x in 0..w {
                    if img.get_pixel(x, y).0[0] < 128 {
                        let idx = y as usize * row_bytes + x as usize / 8;
                        packed[idx] |= 0x80_u8 >> (x % 8);
                    }
                }
            }
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::One);
            enc.set_pixel_dims(Some(png::PixelDimensions {
                xppu,
                yppu: xppu,
                unit: png::Unit::Meter,
            }));
            {
                let mut writer = enc.write_header().map_err(|e| e.to_string())?;
                writer
                    .write_image_data(&packed)
                    .map_err(|e| e.to_string())?;
            }
            Ok(out)
        }
        RasterDepth::Grey8 | RasterDepth::Rgba8 => {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Grayscale);
            enc.set_depth(png::BitDepth::Eight);
            enc.set_pixel_dims(Some(png::PixelDimensions {
                xppu,
                yppu: xppu,
                unit: png::Unit::Meter,
            }));
            let mut data = Vec::with_capacity(w as usize * h as usize);
            for y in 0..h {
                for x in 0..w {
                    data.push(img.get_pixel(x, y).0[0]);
                }
            }
            {
                let mut writer = enc.write_header().map_err(|e| e.to_string())?;
                writer.write_image_data(&data).map_err(|e| e.to_string())?;
            }
            Ok(out)
        }
    }
}

/// Encode a [`Raster`] as an 8-bit BMP.
///
/// Some laser and photoplot tools read BMP only; the pixels are identical to
/// the PNG output.
///
/// # Rules
/// - Always 8-bit grey: the 1-bit depth is a PNG option only.
pub fn raster_bmp(r: &Raster) -> Result<Vec<u8>, String> {
    let grey = raster_grey8(r)?;
    let mut buf = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageLuma8(grey)
        .write_to(&mut buf, image::ImageFormat::Bmp)
        .map_err(|e| e.to_string())?;
    Ok(buf.into_inner())
}

fn raster_grey8(r: &Raster) -> Result<GrayImage, String> {
    match &r.pixels {
        RasterPixels::Grey(g) => Ok(g.clone()),
        RasterPixels::Rgba(rgb) => {
            let mut g = GrayImage::new(r.width, r.height);
            for (x, y, px) in rgb.enumerate_pixels() {
                let v = px.0[0];
                g.put_pixel(x, y, Luma([v]));
            }
            Ok(g)
        }
    }
}

fn svg_ink_fill(invert: bool) -> &'static str {
    if invert { "white" } else { "black" }
}

fn svg_clear_fill(invert: bool) -> &'static str {
    if invert { "black" } else { "white" }
}

fn append_svg_fab_stroke(
    out: &mut String,
    fab_points: &[Point],
    width_mm: f64,
    closed: bool,
    opts: &RasterOptions,
    w: f64,
    stroke: &str,
) {
    if fab_points.len() < 2 {
        return;
    }
    let d: String = fab_points
        .iter()
        .enumerate()
        .map(|(i, pt)| {
            let x = fab_x_mm(*pt, opts, w);
            let y = pt.y + opts.margin_mm;
            if i == 0 {
                format!("M {x:.6} {y:.6}")
            } else {
                format!("L {x:.6} {y:.6}")
            }
        })
        .collect::<Vec<_>>()
        .join(" ");
    let z = if closed { " Z" } else { "" };
    out.push_str(&format!(
        "<path d=\"{d}{z}\" fill=\"none\" stroke=\"{stroke}\" stroke-width=\"{width_mm}\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>\n"
    ));
}

fn fab_x_mm(fab: Point, opts: &RasterOptions, w: f64) -> f64 {
    let x = fab.x + opts.margin_mm;
    if opts.mirror { w - x } else { x }
}

fn append_svg_outline(out: &mut String, p: &Project, opts: &RasterOptions, w: f64, invert: bool) {
    let edge = profile_edge(p);
    append_svg_fab_stroke(out, &edge, 0.12, true, opts, w, svg_ink_fill(invert));
}

fn append_svg_registration(
    out: &mut String,
    p: &Project,
    opts: &RasterOptions,
    w: f64,
    reg: RegistrationMarks,
    invert: bool,
) {
    let board_w = p.board.width;
    let board_h = p.board.height;
    let inset = reg.inset_mm;
    let corners = [
        Point::new(inset, inset),
        Point::new(board_w - inset, inset),
        Point::new(board_w - inset, board_h - inset),
        Point::new(inset, board_h - inset),
    ];
    let ink = svg_ink_fill(invert);
    let paper = svg_clear_fill(invert);
    for corner in corners {
        let fab = fabrication_point(p, corner);
        let cx = fab_x_mm(fab, opts, w);
        let cy = fab.y + opts.margin_mm;
        match reg.shape {
            RegMarkShape::Cross => {
                let half = reg.size_mm / 2.0;
                out.push_str(&format!(
                    "<line x1=\"{:.6}\" y1=\"{cy:.6}\" x2=\"{:.6}\" y2=\"{cy:.6}\" stroke=\"{ink}\" stroke-width=\"0.12\"/>\n",
                    cx - half,
                    cx + half
                ));
                out.push_str(&format!(
                    "<line x1=\"{cx:.6}\" y1=\"{:.6}\" x2=\"{cx:.6}\" y2=\"{:.6}\" stroke=\"{ink}\" stroke-width=\"0.12\"/>\n",
                    cy - half,
                    cy + half
                ));
            }
            RegMarkShape::Ring => {
                let outer = reg.size_mm / 2.0;
                let inner = (outer * 0.6).max(0.05);
                out.push_str(&format!(
                    "<circle cx=\"{cx:.6}\" cy=\"{cy:.6}\" r=\"{outer}\" fill=\"{ink}\"/>\n"
                ));
                out.push_str(&format!(
                    "<circle cx=\"{cx:.6}\" cy=\"{cy:.6}\" r=\"{inner}\" fill=\"{paper}\"/>\n"
                ));
            }
        }
    }
}

fn append_svg_drill_marks(
    out: &mut String,
    p: &Project,
    opts: &RasterOptions,
    w: f64,
    size_mm: f64,
    invert: bool,
) {
    if !(0.05..=10.0).contains(&size_mm) {
        return;
    }
    let half = size_mm / 2.0;
    let stroke = svg_ink_fill(invert);
    for center in drill_centers(p) {
        let cx = fab_x_mm(center, opts, w);
        let cy = center.y + opts.margin_mm;
        out.push_str(&format!(
            "<line x1=\"{:.6}\" y1=\"{cy:.6}\" x2=\"{:.6}\" y2=\"{cy:.6}\" stroke=\"{stroke}\" stroke-width=\"0.12\"/>\n",
            cx - half,
            cx + half
        ));
        out.push_str(&format!(
            "<line x1=\"{cx:.6}\" y1=\"{:.6}\" x2=\"{cx:.6}\" y2=\"{:.6}\" stroke=\"{stroke}\" stroke-width=\"0.12\"/>\n",
            cy - half,
            cy + half
        ));
    }
}

fn append_svg_layer_shapes(
    out: &mut String,
    shapes: &[Shape],
    opts: &RasterOptions,
    w: f64,
    ink: &str,
    paper: &str,
) {
    for shape in shapes {
        match shape {
            Shape::Polygon(points, pol) => {
                if points.len() >= 2 {
                    let d: String = points
                        .iter()
                        .enumerate()
                        .map(|(i, pt)| {
                            let x = fab_x_mm(*pt, opts, w);
                            let y = pt.y + opts.margin_mm;
                            if i == 0 {
                                format!("M {x:.6} {y:.6}")
                            } else {
                                format!("L {x:.6} {y:.6}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    let fill = if *pol == ShapePolarity::Positive {
                        ink
                    } else {
                        paper
                    };
                    out.push_str(&format!(
                        "<path d=\"{d} Z\" fill=\"{fill}\" stroke=\"none\"/>\n"
                    ));
                }
            }
            Shape::EvenOddRegion(rings) => {
                let mut d = String::new();
                for points in rings {
                    if points.len() < 2 {
                        continue;
                    }
                    let sub: String = points
                        .iter()
                        .enumerate()
                        .map(|(i, pt)| {
                            let x = fab_x_mm(*pt, opts, w);
                            let y = pt.y + opts.margin_mm;
                            if i == 0 {
                                format!("M {x:.6} {y:.6}")
                            } else {
                                format!("L {x:.6} {y:.6}")
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    if d.is_empty() {
                        d = format!("{sub} Z");
                    } else {
                        d.push_str(&format!(" {sub} Z"));
                    }
                }
                if !d.is_empty() {
                    out.push_str(&format!(
                        "<path d=\"{d}\" fill=\"{ink}\" fill-rule=\"evenodd\" stroke=\"none\"/>\n"
                    ));
                }
            }
            Shape::Disk(center, r, pol) => {
                let fill = if *pol == ShapePolarity::Positive {
                    ink
                } else {
                    paper
                };
                out.push_str(&format!(
                    "<circle cx=\"{:.6}\" cy=\"{:.6}\" r=\"{r}\" fill=\"{fill}\"/>\n",
                    fab_x_mm(*center, opts, w),
                    center.y + opts.margin_mm
                ));
            }
            Shape::Stroke(points, width, closed, pol) => {
                let stroke = if *pol == ShapePolarity::Positive {
                    ink
                } else {
                    paper
                };
                append_svg_fab_stroke(out, points, *width, *closed, opts, w, stroke);
            }
        }
    }
}

/// Write the same layer as a vector SVG instead of sampling pixels.
///
/// The shapes go straight to SVG primitives, so the file stays exact at any
/// zoom; dpi only sets the declared physical size.
///
/// # Rules
/// - `opts.validate()` runs first, mirroring `layer_raster`.
/// - `invert`, `outline`, `registration` and `drill_marks` follow the same
///   order and geometry as `rasterize_shapes`.
/// - Track-like stroke paths use round caps and joins so zoomed SVG matches PNG copper.
/// - Stroke, polygon and circle colours follow shape polarity and `invert`.
///
/// # Dependencies
/// - crates/io/src/layers.rs
pub fn raster_svg(p: &Project, opts: &RasterOptions) -> Result<String, String> {
    opts.validate()?;
    let collected = layer_shapes(p, opts.layer)?;
    let w = p.board.width + 2.0 * opts.margin_mm;
    let h = p.board.height + 2.0 * opts.margin_mm;
    let invert = opts.invert;
    let paper = svg_clear_fill(invert);
    let ink = svg_ink_fill(invert);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}mm\" height=\"{h}mm\" viewBox=\"0 0 {w} {h}\">\n\
         <rect width=\"{w}\" height=\"{h}\" fill=\"{paper}\"/>\n"
    );
    if opts.outline {
        append_svg_outline(&mut out, p, opts, w, invert);
    }
    append_svg_layer_shapes(&mut out, &collected.shapes, opts, w, ink, paper);
    if let Some(reg) = opts.registration {
        append_svg_registration(&mut out, p, opts, w, reg, invert);
    }
    if let Some(mark_mm) = opts.drill_marks {
        append_svg_drill_marks(&mut out, p, opts, w, mark_mm, invert);
    }
    out.push_str("</svg>\n");
    Ok(out)
}

/// Write the standard six layer PNGs for an output job.
pub fn raster_job_pngs(p: &Project) -> Result<Vec<(String, Vec<u8>)>, String> {
    const JOB_DPI: u32 = 1200;
    let specs = [
        ("layer-copper-top.png", FabLayer::CopperTop),
        ("layer-copper-bottom.png", FabLayer::CopperBottom),
        ("layer-mask-top.png", FabLayer::MaskTop),
        ("layer-mask-bottom.png", FabLayer::MaskBottom),
        ("layer-legend-top.png", FabLayer::LegendTop),
        ("layer-legend-bottom.png", FabLayer::LegendBottom),
    ];
    let mut files = Vec::with_capacity(specs.len());
    for (name, layer) in specs {
        let opts = RasterOptions {
            layer,
            dpi: JOB_DPI,
            mirror: false,
            invert: false,
            outline: false,
            registration: None,
            drill_marks: None,
            margin_mm: 0.0,
            depth: RasterDepth::Grey8,
        };
        let raster = layer_raster(p, &opts)?;
        files.push((name.into(), raster_png(&raster)?));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layers::FabLayer;
    use pcbcraft_doc::{CopperZone, Footprint, Layer, Net, Pad, Project, Track, Via, zone_fill};
    use pcbcraft_geom::point_in_polygon;

    fn path_d_attribute(line: &str) -> Option<&str> {
        let start = line.find(" d=\"")? + 4;
        let rest = &line[start..];
        let end = rest.find('"')?;
        Some(&rest[..end])
    }

    fn svg_line_attr<'a>(line: &'a str, name: &'a str) -> Option<&'a str> {
        let needle = format!("{name}=\"");
        let start = line.find(&needle)? + needle.len();
        let rest = &line[start..];
        let end = rest.find('"')?;
        Some(&rest[..end])
    }

    fn parse_raster_path_d_rings(d: &str) -> Result<Vec<Vec<Point>>, String> {
        let tokens: Vec<&str> = d.split_whitespace().collect();
        let mut rings = Vec::new();
        let mut ring = Vec::new();
        let mut index = 0usize;
        while index < tokens.len() {
            match tokens[index] {
                "M" => {
                    if !ring.is_empty() {
                        rings.push(std::mem::take(&mut ring));
                    }
                    index += 1;
                    if index + 1 >= tokens.len() {
                        return Err("path data ended after M".into());
                    }
                    let x: f64 = tokens[index]
                        .parse()
                        .map_err(|_| "path coordinate".to_string())?;
                    index += 1;
                    let y: f64 = tokens[index]
                        .parse()
                        .map_err(|_| "path coordinate".to_string())?;
                    ring.push(Point::new(x, y));
                    index += 1;
                }
                "L" => {
                    index += 1;
                    if index + 1 >= tokens.len() {
                        return Err("path data ended after L".into());
                    }
                    let x: f64 = tokens[index]
                        .parse()
                        .map_err(|_| "path coordinate".to_string())?;
                    index += 1;
                    let y: f64 = tokens[index]
                        .parse()
                        .map_err(|_| "path coordinate".to_string())?;
                    ring.push(Point::new(x, y));
                    index += 1;
                }
                "Z" => {
                    if !ring.is_empty() {
                        rings.push(std::mem::take(&mut ring));
                    }
                    index += 1;
                }
                command => return Err(format!("unsupported path command {command}")),
            }
        }
        if !ring.is_empty() {
            rings.push(ring);
        }
        Ok(rings)
    }

    fn path_d_is_closed(d: &str) -> bool {
        d.split_whitespace().any(|token| token == "Z")
    }

    fn point_on_polyline_stroke(pts: &[Point], closed: bool, at: Point, radius: f64) -> bool {
        if pts.len() < 2 {
            return false;
        }
        let segments = if closed && pts.len() > 2 {
            pts.len()
        } else {
            pts.len().saturating_sub(1)
        };
        for index in 0..segments {
            let a = pts[index];
            let b = pts[(index + 1) % pts.len()];
            if pcbcraft_geom::point_segment(at, a, b) <= radius {
                return true;
            }
        }
        false
    }

    /// Copper at a board point after applying the exported SVG elements in document order.
    fn svg_document_copper_at(
        svg: &str,
        p: &Project,
        opts: &RasterOptions,
        at: Point,
    ) -> Result<bool, String> {
        let pt = board_point_in_svg_mm(p, opts, at);
        let mut copper = false;
        for line in svg.lines() {
            if line.starts_with("<path") {
                let Some(d) = path_d_attribute(line) else {
                    continue;
                };
                let fill = svg_line_attr(line, "fill").unwrap_or("black");
                if fill == "none" {
                    let stroke = svg_line_attr(line, "stroke").unwrap_or("black");
                    if stroke == "none" {
                        continue;
                    }
                    let width_mm: f64 = svg_line_attr(line, "stroke-width")
                        .ok_or_else(|| "stroke path without stroke-width".to_string())?
                        .parse()
                        .map_err(|_| "stroke-width".to_string())?;
                    let rings = parse_raster_path_d_rings(d)?;
                    let Some(pts) = rings.into_iter().next() else {
                        continue;
                    };
                    let closed = path_d_is_closed(d);
                    if point_on_polyline_stroke(&pts, closed, pt, width_mm / 2.0) {
                        copper = stroke == "black";
                    }
                    continue;
                }
                let rings = parse_raster_path_d_rings(d)?;
                let even_odd = line.contains("fill-rule=\"evenodd\"");
                let inside = if even_odd {
                    point_in_even_odd(&rings, pt)
                } else if let Some(ring) = rings.first() {
                    point_in_polygon_ring(ring, pt)
                } else {
                    false
                };
                if inside {
                    copper = fill == "black";
                }
            } else if line.starts_with("<circle") {
                let fill = svg_line_attr(line, "fill").unwrap_or("black");
                if fill == "none" {
                    continue;
                }
                let cx: f64 = svg_line_attr(line, "cx")
                    .ok_or_else(|| "circle without cx".to_string())?
                    .parse()
                    .map_err(|_| "circle cx".to_string())?;
                let cy: f64 = svg_line_attr(line, "cy")
                    .ok_or_else(|| "circle without cy".to_string())?
                    .parse()
                    .map_err(|_| "circle cy".to_string())?;
                let r: f64 = svg_line_attr(line, "r")
                    .ok_or_else(|| "circle without r".to_string())?
                    .parse()
                    .map_err(|_| "circle r".to_string())?;
                if pt.distance(Point::new(cx, cy)) <= r {
                    copper = fill == "black";
                }
            }
        }
        Ok(copper)
    }

    fn even_odd_host_painted_before_inner_pour(
        svg: &str,
        p: &Project,
        opts: &RasterOptions,
    ) -> bool {
        let probe = board_point_in_svg_mm(p, opts, Point::new(20.0, 15.0));
        let host = svg
            .lines()
            .enumerate()
            .find(|(_, line)| line.contains("fill-rule=\"evenodd\""));
        let inner = svg.lines().enumerate().find(|(_, line)| {
            if !(line.starts_with("<path") && line.contains("fill=\"black\"")) {
                return false;
            }
            if line.contains("fill-rule=\"evenodd\"") {
                return false;
            }
            let Some(d) = path_d_attribute(line) else {
                return false;
            };
            parse_raster_path_d_rings(d)
                .ok()
                .and_then(|rings| rings.into_iter().next())
                .is_some_and(|ring| point_in_polygon_ring(&ring, probe))
        });
        match (host, inner) {
            (Some((host_index, _)), Some((inner_index, _))) => host_index < inner_index,
            _ => false,
        }
    }

    /// True when a white filled path repeats a hole subpath already cut by even-odd fill.
    fn even_odd_svg_has_redundant_white_hole_paths(svg: &str) -> bool {
        let even_odd_paths: Vec<&str> = svg
            .lines()
            .filter(|line| line.contains("fill-rule=\"evenodd\""))
            .filter_map(|line| path_d_attribute(line))
            .collect();
        svg.lines().any(|line| {
            if !(line.starts_with("<path")
                && line.contains("fill=\"white\"")
                && line.contains("stroke=\"none\""))
            {
                return false;
            }
            let Some(white_d) = path_d_attribute(line) else {
                return false;
            };
            even_odd_paths
                .iter()
                .any(|black_d| black_d.contains(white_d))
        })
    }

    fn board_point_in_svg_mm(p: &Project, opts: &RasterOptions, at: Point) -> Point {
        let fab = fabrication_point(p, at);
        let w = p.board.width + 2.0 * opts.margin_mm;
        let mut x = fab.x + opts.margin_mm;
        if opts.mirror {
            x = w - x;
        }
        Point::new(x, fab.y + opts.margin_mm)
    }

    fn fab_point_to_svg_mm(p: &Project, opts: &RasterOptions, fab: Point) -> Point {
        let w = p.board.width + 2.0 * opts.margin_mm;
        let mut x = fab.x + opts.margin_mm;
        if opts.mirror {
            x = w - x;
        }
        Point::new(x, fab.y + opts.margin_mm)
    }

    fn assert_copper_matches_between_png_and_emitted_svg(
        img: &GrayImage,
        svg: &str,
        p: &Project,
        opts: &RasterOptions,
        at: Point,
        label: &str,
    ) -> Result<(), String> {
        let png_copper = pixel_at_board(img, p, opts, at) < 128;
        let svg_copper = svg_document_copper_at(svg, p, opts, at)?;
        if png_copper == svg_copper {
            Ok(())
        } else {
            Err(format!(
                "{label}: PNG copper {png_copper} disagrees with emitted SVG copper {svg_copper} at ({}, {})",
                at.x, at.y
            ))
        }
    }

    fn svg_without_first_copper_stroke_path(svg: &str) -> String {
        let mut dropped = false;
        svg.lines()
            .filter(|line| {
                if !dropped && is_layer_svg_stroke_path(line) {
                    dropped = true;
                    return false;
                }
                true
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn point_in_polygon_ring(ring: &[Point], at: Point) -> bool {
        if ring.len() < 3 {
            return false;
        }
        let mut crossings = 0usize;
        let row = at.y;
        for (index, a) in ring.iter().enumerate() {
            let b = ring[(index + 1) % ring.len()];
            if (a.y > row) != (b.y > row) {
                let dx = b.x - a.x;
                if dx.abs() > 1e-12 || a.y != b.y {
                    let x = a.x + (row - a.y) * dx / (b.y - a.y);
                    if at.x < x {
                        crossings += 1;
                    }
                }
            }
        }
        crossings % 2 == 1
    }

    fn point_in_even_odd(rings: &[Vec<Point>], at: Point) -> bool {
        let mut crossings = 0usize;
        let row = at.y;
        for ring in rings {
            if ring.len() < 3 {
                continue;
            }
            for (index, a) in ring.iter().enumerate() {
                let b = ring[(index + 1) % ring.len()];
                if (a.y > row) != (b.y > row) {
                    let dx = b.x - a.x;
                    if dx.abs() > 1e-12 || a.y != b.y {
                        let x = a.x + (row - a.y) * dx / (b.y - a.y);
                        if at.x < x {
                            crossings += 1;
                        }
                    }
                }
            }
        }
        crossings % 2 == 1
    }

    const SVG_MM_TOL: f64 = 0.02;

    fn approx_eq_mm(a: f64, b: f64) -> bool {
        (a - b).abs() <= SVG_MM_TOL
    }

    fn svg_attr_f64(line: &str, key: &str) -> Option<f64> {
        let needle = format!("{key}=\"");
        let start = line.find(&needle)? + needle.len();
        let rest = &line[start..];
        let end = rest.find('"')?;
        rest[..end].parse().ok()
    }

    fn svg_line_endpoints(line: &str) -> Option<(f64, f64, f64, f64)> {
        Some((
            svg_attr_f64(line, "x1")?,
            svg_attr_f64(line, "y1")?,
            svg_attr_f64(line, "x2")?,
            svg_attr_f64(line, "y2")?,
        ))
    }

    fn svg_has_cross_at(svg: &str, cx: f64, cy: f64, half: f64) -> bool {
        let mut horiz = false;
        let mut vert = false;
        for line in svg.lines().filter(|line| line.contains("<line")) {
            let Some((x1, y1, x2, y2)) = svg_line_endpoints(line) else {
                continue;
            };
            if approx_eq_mm(y1, cy)
                && approx_eq_mm(y2, cy)
                && approx_eq_mm(x1, cx - half)
                && approx_eq_mm(x2, cx + half)
            {
                horiz = true;
            }
            if approx_eq_mm(x1, cx)
                && approx_eq_mm(x2, cx)
                && approx_eq_mm(y1, cy - half)
                && approx_eq_mm(y2, cy + half)
            {
                vert = true;
            }
        }
        horiz && vert
    }

    fn assert_svg_cross_at(
        svg: &str,
        cx: f64,
        cy: f64,
        half: f64,
        label: &str,
    ) -> Result<(), String> {
        if svg_has_cross_at(svg, cx, cy, half) {
            Ok(())
        } else {
            Err(format!(
                "{label}: expected a {half} mm cross at ({cx}, {cy})"
            ))
        }
    }

    fn svg_background_rect_fill(svg: &str) -> Option<&str> {
        svg.lines()
            .find(|line| line.starts_with("<rect width="))
            .and_then(|line| {
                let start = line.find("fill=\"")? + 6;
                let rest = &line[start..];
                let end = rest.find('"')?;
                Some(&rest[..end])
            })
    }

    fn svg_board_outline_path_d(svg: &str) -> Option<&str> {
        svg.lines()
            .find(|line| {
                line.starts_with("<path")
                    && line.contains("fill=\"none\"")
                    && line.contains("stroke-width=\"0.12\"")
            })
            .and_then(path_d_attribute)
    }

    fn svg_line_fill(line: &str) -> Option<String> {
        let start = line.find("fill=\"")? + 6;
        let rest = &line[start..];
        let end = rest.find('"')?;
        Some(rest[..end].to_string())
    }

    fn svg_simple_path_ring(d: &str) -> Option<Vec<Point>> {
        let mut ring = Vec::new();
        let mut parts = d.split_whitespace();
        while let Some(token) = parts.next() {
            match token {
                "M" | "L" => {
                    let x: f64 = parts.next()?.parse().ok()?;
                    let y: f64 = parts.next()?.parse().ok()?;
                    ring.push(Point::new(x, y));
                }
                "Z" => {}
                _ => return None,
            }
        }
        if ring.len() >= 3 { Some(ring) } else { None }
    }

    /// Last painted fill at a point in SVG mm space (background rect, then layer shapes).
    fn svg_fill_at_point(svg: &str, x: f64, y: f64) -> Option<String> {
        let at = Point::new(x, y);
        let mut hit = None;
        for line in svg.lines() {
            if line.contains("<circle") {
                let Some(lcx) = svg_attr_f64(line, "cx") else {
                    continue;
                };
                let Some(lcy) = svg_attr_f64(line, "cy") else {
                    continue;
                };
                let Some(lr) = svg_attr_f64(line, "r") else {
                    continue;
                };
                if at.distance(Point::new(lcx, lcy)) <= lr + SVG_MM_TOL {
                    hit = svg_line_fill(line);
                }
            } else if line.starts_with("<path")
                && line.contains("stroke=\"none\"")
                && !line.contains("fill-rule=\"evenodd\"")
            {
                let Some(d) = path_d_attribute(line) else {
                    continue;
                };
                let Some(fill) = svg_line_fill(line) else {
                    continue;
                };
                if let Some(ring) = svg_simple_path_ring(d)
                    && point_in_polygon_ring(&ring, at)
                {
                    hit = Some(fill);
                }
            } else if line.starts_with("<rect width=") {
                let Some(rw) = svg_attr_f64(line, "width") else {
                    continue;
                };
                let Some(rh) = svg_attr_f64(line, "height") else {
                    continue;
                };
                if (0.0..=rw).contains(&at.x) && (0.0..=rh).contains(&at.y) {
                    hit = svg_line_fill(line);
                }
            }
        }
        hit
    }

    fn assert_drill_marks_match_png(
        p: &Project,
        opts: &RasterOptions,
        img: &GrayImage,
        mark_mm: f64,
        arm_board: Point,
        label: &str,
    ) -> Result<(), String> {
        let half = mark_mm / 2.0;
        let svg = raster_svg(p, opts)?;
        let centers = drill_centers(p);
        if centers.len() != 1 {
            return Err(format!("{label}: expected one drill centre"));
        }
        let svg_center = fab_point_to_svg_mm(p, opts, centers[0]);
        assert_svg_cross_at(&svg, svg_center.x, svg_center.y, half, label)?;
        if pixel_at_board(img, p, opts, arm_board) >= 128 {
            return Err(format!(
                "{label}: PNG should draw the mark on the cross arm"
            ));
        }
        Ok(())
    }

    fn pad_project(diameter_mm: f64) -> Result<Project, String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 40.0;
        let pad = Pad {
            number: "1".into(),
            offset: Point::new(15.0, -15.0),
            diameter: diameter_mm,
            net: None,
            castellated: None,
            geometry: None,
        };
        p.board.footprints.push(Footprint {
            id: 9001,
            component: 9002,
            position: Point::default(),
            rotation: 0.0,
            locked: None,
            side: None,
            pads: vec![pad],
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.components.push(pcbcraft_doc::Component {
            sourcing: Default::default(),
            sheet: 0,
            instance: None,
            prototype: None,
            id: 9002,
            reference: "R99".into(),
            value: "x".into(),
            kind: "resistor".into(),
            position: Point::default(),
            rotation: 0.0,
            pins: vec![
                pcbcraft_doc::Pin {
                    number: "1".into(),
                    name: String::new(),
                    offset: Point::default(),
                    net: None,
                    electrical_type: "passive".into(),
                    direction: None,
                    unit: 1,
                    appearances: vec![],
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
            fields: vec![],
            compliance: Default::default(),
            include_in_bom: true,
            include_in_placement: true,
            part: None,
        });
        p.validate()?;
        Ok(p)
    }

    fn base_opts(layer: FabLayer) -> RasterOptions {
        RasterOptions {
            layer,
            dpi: 1000,
            mirror: false,
            invert: false,
            outline: false,
            registration: None,
            drill_marks: None,
            margin_mm: 0.0,
            depth: RasterDepth::Grey8,
        }
    }

    fn count_ink_run(img: &GrayImage) -> (u32, u32) {
        let mut min_x = u32::MAX;
        let mut max_x = 0u32;
        for (x, y, px) in img.enumerate_pixels() {
            if px.0[0] < 128 {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
            let _ = y;
        }
        (min_x, max_x)
    }

    #[test]
    fn a_ten_millimetre_pad_at_1000_dpi_is_394_pixels_wide() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let raster = layer_raster(&p, &base_opts(FabLayer::CopperTop))?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let (min_x, max_x) = count_ink_run(&img);
        let width = max_x.saturating_sub(min_x) + 1;
        assert!(
            (393..=395).contains(&width),
            "pad width in pixels was {width}"
        );
        Ok(())
    }

    #[test]
    fn invert_leaves_the_pad_as_the_only_clear_area() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.invert = true;
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let mut light = 0u32;
        let mut dark = 0u32;
        for (_, _, px) in img.enumerate_pixels() {
            if px.0[0] >= 128 {
                light += 1;
            } else {
                dark += 1;
            }
        }
        assert!(dark > light, "most pixels should be dark when inverted");
        assert!(light > 100, "pad should remain a clear island");
        Ok(())
    }

    #[test]
    fn mirror_flips_x_about_the_image_centre() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let mut left = base_opts(FabLayer::CopperTop);
        left.mirror = false;
        let mut right = base_opts(FabLayer::CopperTop);
        right.mirror = true;
        let RasterPixels::Grey(a) = layer_raster(&p, &left)?.pixels else {
            return Err("expected grey".into());
        };
        let RasterPixels::Grey(b) = layer_raster(&p, &right)?.pixels else {
            return Err("expected grey".into());
        };
        let (amin, amax) = count_ink_run(&a);
        let (bmin, bmax) = count_ink_run(&b);
        let aw = amax - amin;
        let bw = bmax - bmin;
        assert_eq!(aw, bw);
        let mirrored_min = a.width() - 1 - amax;
        assert!(
            bmin.abs_diff(mirrored_min) <= 2,
            "mirror should flip horizontal placement"
        );
        Ok(())
    }

    #[test]
    fn registration_marks_sit_at_all_four_corners_at_the_inset() -> Result<(), String> {
        let p = pad_project(5.0)?;
        let mut opts = base_opts(FabLayer::Profile);
        opts.registration = Some(RegistrationMarks {
            inset_mm: 2.0,
            size_mm: 1.0,
            shape: RegMarkShape::Cross,
        });
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let inset = 2.0;
        let board_corners = [
            Point::new(inset, inset),
            Point::new(p.board.width - inset, inset),
            Point::new(p.board.width - inset, p.board.height - inset),
            Point::new(inset, p.board.height - inset),
        ];
        for corner in board_corners {
            let fab = fabrication_point(&p, corner);
            let px = fab_to_px(fab, &opts, img.width(), opts.mirror);
            let cx = px.x.round() as u32;
            let cy = px.y.round() as u32;
            let mut found = false;
            for dx in 0..8 {
                for dy in 0..8 {
                    let x = cx.saturating_add(dx).min(img.width() - 1);
                    let y = cy.saturating_add(dy).min(img.height() - 1);
                    if img.get_pixel(x, y).0[0] < 128 {
                        found = true;
                    }
                }
            }
            assert!(found, "registration mark missing near ({cx},{cy})");
        }
        Ok(())
    }

    fn phys_from_png(bytes: &[u8]) -> Result<(u32, u32), String> {
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let reader = decoder.read_info().map_err(|e| e.to_string())?;
        let info = reader.info();
        let dims = info
            .pixel_dims
            .ok_or_else(|| "png missing pHYs chunk".to_string())?;
        Ok((dims.xppu, dims.yppu))
    }

    #[test]
    fn png_carries_pixel_dimensions_for_the_dpi() -> Result<(), String> {
        let p = pad_project(5.0)?;
        let raster = layer_raster(&p, &base_opts(FabLayer::CopperTop))?;
        let bytes = raster_png(&raster)?;
        let (xppu, yppu) = phys_from_png(&bytes)?;
        assert_eq!(xppu, 39370);
        assert_eq!(yppu, 39370);
        Ok(())
    }

    #[test]
    fn one_bit_png_has_bit_depth_one_and_round_trips_through_the_image_crate() -> Result<(), String>
    {
        let p = pad_project(8.0)?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.depth = RasterDepth::Bits1;
        let raster = layer_raster(&p, &opts)?;
        let bytes = raster_png(&raster)?;
        let decoder = png::Decoder::new(std::io::Cursor::new(&bytes));
        let reader = decoder.read_info().map_err(|e| e.to_string())?;
        assert_eq!(reader.info().bit_depth, png::BitDepth::One);
        let loaded = image::load_from_memory(&bytes).map_err(|e| e.to_string())?;
        assert_eq!(loaded.width(), raster.width);
        Ok(())
    }

    #[test]
    fn bmp_output_decodes_to_the_same_pixels_as_the_png() -> Result<(), String> {
        let p = pad_project(6.0)?;
        let raster = layer_raster(&p, &base_opts(FabLayer::CopperTop))?;
        let png_bytes = raster_png(&raster)?;
        let bmp_bytes = raster_bmp(&raster)?;
        let from_png = image::load_from_memory(&png_bytes).map_err(|e| e.to_string())?;
        let from_bmp = image::load_from_memory(&bmp_bytes).map_err(|e| e.to_string())?;
        assert_eq!(from_png.width(), from_bmp.width());
        assert_eq!(from_png.height(), from_bmp.height());
        Ok(())
    }

    #[test]
    fn drill_centre_marks_leave_ink_at_each_hole() -> Result<(), String> {
        let mut p = Project::default();
        p.board.width = 30.0;
        p.board.height = 30.0;
        p.nets.push(pcbcraft_doc::Net {
            id: 2,
            name: "N".into(),
            ..Default::default()
        });
        p.board.vias.push(pcbcraft_doc::Via {
            id: 1,
            net: 2,
            position: Point::new(10.0, 12.0),
            diameter: 1.4,
            drill: 0.8,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.drill_marks = Some(1.0);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let fab = fabrication_point(&p, Point::new(10.0, 12.0));
        let px = fab_to_px(fab, &opts, img.width(), opts.mirror);
        let cx = px.x.round() as u32;
        let cy = px.y.round() as u32;
        let mut found = false;
        for dx in 0..6 {
            for dy in 0..6 {
                let x = cx.saturating_add(dx).min(img.width() - 1);
                let y = cy.saturating_add(dy).min(img.height() - 1);
                if img.get_pixel(x, y).0[0] < 128 {
                    found = true;
                }
            }
        }
        assert!(found, "drill centre mark missing near the via");
        Ok(())
    }

    #[test]
    fn too_large_a_raster_is_refused_with_its_size_in_the_reason() -> Result<(), String> {
        let mut p = Project::default();
        p.board.width = 500.0;
        p.board.height = 500.0;
        p.validate()?;
        let opts = RasterOptions {
            layer: FabLayer::CopperTop,
            dpi: 4800,
            mirror: false,
            invert: false,
            outline: false,
            registration: None,
            drill_marks: None,
            margin_mm: 0.0,
            depth: RasterDepth::Grey8,
        };
        let err = match layer_raster(&p, &opts) {
            Err(reason) => reason,
            Ok(_) => return Err("expected an oversized raster to be refused".into()),
        };
        assert!(err.contains("500"), "reason should name width: {err}");
        assert!(
            err.contains("64 million"),
            "reason should cite limit: {err}"
        );
        Ok(())
    }

    #[test]
    fn invert_changes_svg_output_to_match_png_or_errors_clearly() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.invert = true;
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let svg = raster_svg(&p, &opts)?;
        assert_eq!(
            svg_background_rect_fill(&svg),
            Some("black"),
            "inverted export uses dark paper in the background rect"
        );
        let fp = &p.board.footprints[0];
        let pad_board = fp.pad_world_position(&fp.pads[0]);
        let pad = board_point_in_svg_mm(&p, &opts, pad_board);
        assert_eq!(
            svg_fill_at_point(&svg, pad.x, pad.y).as_deref(),
            Some("white"),
            "inverted export draws the pad in clear ink"
        );
        assert!(
            pixel_at_board(&img, &p, &opts, pad_board) >= 128,
            "PNG leaves the pad as the only clear area"
        );
        Ok(())
    }

    #[test]
    fn outline_changes_svg_output_to_match_png_or_errors_clearly() -> Result<(), String> {
        let p = pad_project(8.0)?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.outline = true;
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let svg = raster_svg(&p, &opts)?;
        let edge = profile_edge(&p);
        let start = fab_point_to_svg_mm(&p, &opts, edge[0]);
        let d =
            svg_board_outline_path_d(&svg).ok_or("outline export should draw a board edge path")?;
        let expect = format!("M {:.6} {:.6}", start.x, start.y);
        assert!(
            d.starts_with(&expect),
            "outline path should start on the profile edge: {d}"
        );
        assert!(
            pixel_at_board(&img, &p, &opts, Point::new(0.0, 20.0)) < 128,
            "PNG should ink the board outline stroke"
        );
        Ok(())
    }

    #[test]
    fn registration_changes_svg_output_to_match_png_or_errors_clearly() -> Result<(), String> {
        let p = pad_project(5.0)?;
        let mut opts = base_opts(FabLayer::Profile);
        let reg = RegistrationMarks {
            inset_mm: 2.0,
            size_mm: 1.0,
            shape: RegMarkShape::Cross,
        };
        opts.registration = Some(reg);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let svg = raster_svg(&p, &opts)?;
        let corner = fabrication_point(&p, Point::new(reg.inset_mm, reg.inset_mm));
        let center = fab_point_to_svg_mm(&p, &opts, corner);
        assert_svg_cross_at(
            &svg,
            center.x,
            center.y,
            reg.size_mm / 2.0,
            "top left registration mark",
        )?;
        assert!(
            pixel_at_board(&img, &p, &opts, Point::new(reg.inset_mm, reg.inset_mm)) < 128,
            "PNG should ink the registration cross"
        );
        Ok(())
    }

    #[test]
    fn drill_marks_changes_svg_output_to_match_png_or_errors_clearly() -> Result<(), String> {
        let mut p = Project::default();
        p.board.width = 30.0;
        p.board.height = 30.0;
        p.nets.push(pcbcraft_doc::Net {
            id: 2,
            name: "N".into(),
            ..Default::default()
        });
        p.board.vias.push(pcbcraft_doc::Via {
            id: 1,
            net: 2,
            position: Point::new(10.0, 12.0),
            diameter: 1.4,
            drill: 0.8,
            from_layer: None,
            to_layer: None,
            covering: None,
            backdrill: Default::default(),
            covering_bottom: Default::default(),
            preserved: Default::default(),
        });
        p.validate()?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.drill_marks = Some(1.0);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        assert_drill_marks_match_png(
            &p,
            &opts,
            &img,
            1.0,
            Point::new(10.35, 12.0),
            "via drill centre mark with zero drill origin",
        )?;
        p.board.drill_origin = Point::new(1.5, 2.0);
        p.validate()?;
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        assert_drill_marks_match_png(
            &p,
            &opts,
            &img,
            1.0,
            Point::new(10.35, 12.0),
            "via drill centre mark with non-zero drill origin",
        )?;
        Ok(())
    }

    #[test]
    fn raster_svg_of_the_sample_board_is_well_formed_and_sized() -> Result<(), String> {
        let p = pad_project(5.0)?;
        let mut opts = base_opts(FabLayer::CopperTop);
        opts.margin_mm = 1.0;
        let svg = raster_svg(&p, &opts)?;
        assert!(svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        let w = p.board.width + 2.0 * opts.margin_mm;
        let h = p.board.height + 2.0 * opts.margin_mm;
        assert!(
            svg.contains(&format!("viewBox=\"0 0 {w} {h}\"")),
            "viewBox matches board size plus margin"
        );
        assert!(
            svg.contains("<circle") || svg.contains("<path"),
            "top copper shows pad geometry"
        );
        let profile = raster_svg(&p, &base_opts(FabLayer::Profile))?;
        assert!(
            !profile.contains("<circle"),
            "profile layer omits pad disks"
        );
        Ok(())
    }

    fn is_layer_svg_stroke_path(line: &str) -> bool {
        line.contains("<path")
            && line.contains("fill=\"none\"")
            && line.contains("stroke=\"black\"")
    }

    fn assert_layer_svg_stroke_paths_use_round_caps_and_joins(svg: &str) -> Result<(), String> {
        let mut strokes = 0u32;
        for line in svg.lines() {
            if !is_layer_svg_stroke_path(line) {
                continue;
            }
            strokes += 1;
            if !line.contains("stroke-linecap=\"round\"") {
                return Err(format!("stroke path missing round linecap: {line}"));
            }
            if !line.contains("stroke-linejoin=\"round\"") {
                return Err(format!("stroke path missing round linejoin: {line}"));
            }
        }
        if strokes == 0 {
            return Err("expected at least one stroke path in layer SVG".into());
        }
        Ok(())
    }

    #[test]
    fn stroke_paths_in_layer_svg_use_round_caps_and_joins() -> Result<(), String> {
        let p = pour_with_foreign_track()?;
        let svg = raster_svg(&p, &base_opts(FabLayer::CopperTop))?;
        assert_layer_svg_stroke_paths_use_round_caps_and_joins(&svg)
    }

    fn svg_stroke_paths_markup(markup: &str) -> Vec<&str> {
        markup
            .lines()
            .filter(|line| {
                line.contains("<path")
                    && line.contains("fill=\"none\"")
                    && line.contains("stroke=\"")
            })
            .collect()
    }

    fn svg_layer_stroke_markup(p: &Project, opts: &RasterOptions, shapes: &[Shape]) -> String {
        let w = p.board.width + 2.0 * opts.margin_mm;
        let ink = svg_ink_fill(opts.invert);
        let paper = svg_clear_fill(opts.invert);
        let mut out = String::new();
        append_svg_layer_shapes(&mut out, shapes, opts, w, ink, paper);
        out
    }

    fn sample_stroke_shapes(polarity: ShapePolarity, y_mm: f64) -> Vec<Shape> {
        vec![Shape::Stroke(
            vec![Point::new(5.0, y_mm), Point::new(25.0, y_mm)],
            0.8,
            false,
            polarity,
        )]
    }

    #[test]
    fn a_positive_stroke_is_still_written_black() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let opts = base_opts(FabLayer::CopperTop);
        let markup = svg_layer_stroke_markup(
            &p,
            &opts,
            &sample_stroke_shapes(ShapePolarity::Positive, 10.0),
        );
        let paths = svg_stroke_paths_markup(&markup);
        assert_eq!(paths.len(), 1, "expected one stroke path: {markup}");
        assert!(
            paths[0].contains("stroke=\"black\""),
            "positive stroke should use black ink: {}",
            paths[0]
        );
        Ok(())
    }

    #[test]
    fn a_negative_stroke_is_written_with_a_white_stroke_colour() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let opts = base_opts(FabLayer::CopperTop);
        let markup = svg_layer_stroke_markup(
            &p,
            &opts,
            &sample_stroke_shapes(ShapePolarity::Negative, 15.0),
        );
        let paths = svg_stroke_paths_markup(&markup);
        assert_eq!(paths.len(), 1, "expected one stroke path: {markup}");
        assert!(
            paths[0].contains("stroke=\"white\""),
            "negative stroke should use white ink: {}",
            paths[0]
        );
        Ok(())
    }

    #[test]
    fn raster_svg_stroke_polarity_covers_both_positive_and_negative() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let opts = base_opts(FabLayer::CopperTop);
        let shapes = [
            sample_stroke_shapes(ShapePolarity::Positive, 8.0),
            sample_stroke_shapes(ShapePolarity::Negative, 18.0),
        ]
        .concat();
        let markup = svg_layer_stroke_markup(&p, &opts, &shapes);
        let paths = svg_stroke_paths_markup(&markup);
        assert_eq!(paths.len(), 2, "expected two stroke paths: {markup}");
        assert!(
            paths.iter().any(|line| line.contains("stroke=\"black\"")),
            "one stroke should be black"
        );
        assert!(
            paths.iter().any(|line| line.contains("stroke=\"white\"")),
            "one stroke should be white"
        );
        Ok(())
    }

    fn is_layer_svg_fill_path(line: &str) -> bool {
        line.contains("<path")
            && !line.contains("fill=\"none\"")
            && line.contains("stroke=\"none\"")
    }

    fn assert_layer_svg_fill_markup_unchanged(svg: &str) -> Result<(), String> {
        for line in svg.lines() {
            if line.contains("stroke=\"none\"") && line.contains("stroke-linecap") {
                return Err(format!("fill-only path must not set stroke caps: {line}"));
            }
            if line.starts_with("<circle") && line.contains("stroke-linecap") {
                return Err(format!("filled circle must not set stroke caps: {line}"));
            }
        }
        Ok(())
    }

    #[test]
    fn filled_pads_pours_and_circles_in_layer_svg_are_unchanged() -> Result<(), String> {
        let mut p = pad_project(8.0)?;
        p.board.vias.push(Via {
            id: 77,
            net: 0,
            position: Point::new(30.0, 30.0),
            diameter: 1.0,
            drill: 0.5,
            from_layer: None,
            to_layer: None,
            covering: None,
            covering_bottom: None,
            backdrill: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.validate()?;
        let svg = raster_svg(&p, &base_opts(FabLayer::CopperTop))?;
        assert_layer_svg_fill_markup_unchanged(&svg)?;
        assert!(
            svg.lines().any(is_layer_svg_fill_path),
            "pad disks still export as filled paths without stroke"
        );
        assert!(
            svg.contains("<circle"),
            "via disks still export as filled circles"
        );
        let pour_svg = raster_svg(&pour_with_foreign_track()?, &base_opts(FabLayer::CopperTop))?;
        assert_layer_svg_fill_markup_unchanged(&pour_svg)?;
        assert!(
            pour_svg.lines().any(is_layer_svg_fill_path),
            "copper pours still export as fill-only paths"
        );
        Ok(())
    }

    fn pixel_at_board(img: &GrayImage, p: &Project, opts: &RasterOptions, at: Point) -> u8 {
        let fab = fabrication_point(p, at);
        let x = mm_to_px(fab.x, opts.dpi, opts.margin_mm).round() as u32;
        let y = mm_to_px(fab.y, opts.dpi, opts.margin_mm).round() as u32;
        img.get_pixel(
            x.min(img.width().saturating_sub(1)),
            y.min(img.height().saturating_sub(1)),
        )
        .0[0]
    }

    fn pour_with_foreign_track() -> Result<Project, String> {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        p.board.zones.push(CopperZone {
            id: 10,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(40.0, 0.0),
                Point::new(40.0, 30.0),
                Point::new(0.0, 30.0),
                Point::new(0.0, 0.0),
            ],
            cutouts: vec![],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        p.board.tracks.push(Track {
            id: 30,
            net: 2,
            start: Point::new(5.0, 15.0),
            end: Point::new(35.0, 15.0),
            width: 0.5,
            layer: Layer::Front,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.validate()?;
        Ok(p)
    }

    #[test]
    fn a_poured_zone_rasterises_with_its_clearance_gap() -> Result<(), String> {
        let p = pour_with_foreign_track()?;
        let fill = zone_fill(&p, &p.board.zones[0])?;
        let void_beside_track = Point::new(12.0, 14.65);
        assert!(
            !fill.contains(void_beside_track),
            "the pour leaves a clearance void beside the foreign track"
        );
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        assert!(
            pixel_at_board(&img, &p, &opts, void_beside_track) >= 128,
            "the clearance gap shows as white pixels"
        );
        assert!(
            pixel_at_board(&img, &p, &opts, Point::new(20.0, 15.0)) < 128,
            "the foreign track stays visible as black pixels"
        );
        let svg = raster_svg(&p, &opts)?;
        assert!(
            !even_odd_svg_has_redundant_white_hole_paths(&svg),
            "even-odd pours must not add separate white paths over holes"
        );
        assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &svg,
            &p,
            &opts,
            void_beside_track,
            "the clearance gap",
        )?;
        assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &svg,
            &p,
            &opts,
            Point::new(20.0, 15.0),
            "the foreign track",
        )?;
        Ok(())
    }

    #[test]
    fn png_and_svg_copper_match_samples_from_emitted_svg() -> Result<(), String> {
        let p = pour_with_foreign_track()?;
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let svg = raster_svg(&p, &opts)?;
        assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &svg,
            &p,
            &opts,
            Point::new(12.0, 14.65),
            "pour clearance beside a foreign track",
        )?;
        assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &svg,
            &p,
            &opts,
            Point::new(20.0, 15.0),
            "foreign track centre",
        )?;
        Ok(())
    }

    #[test]
    fn svg_writer_dropped_pour_or_track_path_fails_copper_match() -> Result<(), String> {
        let p = pour_with_foreign_track()?;
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let svg = raster_svg(&p, &opts)?;
        let faulted = svg_without_first_copper_stroke_path(&svg);
        match assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &faulted,
            &p,
            &opts,
            Point::new(20.0, 15.0),
            "dropped track stroke",
        ) {
            Err(_) => Ok(()),
            Ok(()) => Err(
                "dropping a track stroke from the emitted SVG must break PNG versus SVG copper match"
                    .into(),
            ),
        }
    }

    #[test]
    fn a_zone_inside_a_larger_zones_cutout_still_rasterises_when_listed_first() -> Result<(), String>
    {
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        let cutout = vec![
            Point::new(15.0, 10.0),
            Point::new(25.0, 10.0),
            Point::new(25.0, 20.0),
            Point::new(15.0, 20.0),
            Point::new(15.0, 10.0),
        ];
        p.board.zones.push(CopperZone {
            id: 10,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(16.0, 11.0),
                Point::new(24.0, 11.0),
                Point::new(24.0, 19.0),
                Point::new(16.0, 19.0),
                Point::new(16.0, 11.0),
            ],
            cutouts: vec![],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        p.board.zones.push(CopperZone {
            id: 11,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(40.0, 0.0),
                Point::new(40.0, 30.0),
                Point::new(0.0, 30.0),
                Point::new(0.0, 0.0),
            ],
            cutouts: vec![cutout],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        p.validate()?;
        let inside_cutout = Point::new(20.0, 15.0);
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        assert!(
            pixel_at_board(&img, &p, &opts, inside_cutout) < 128,
            "the inner zone stays visible after the host cutout is cleared"
        );
        let svg = raster_svg(&p, &opts)?;
        assert!(
            !even_odd_svg_has_redundant_white_hole_paths(&svg),
            "nested pours must not paint white paths over even-odd holes"
        );
        assert!(
            // The SVG copper probe inside the cutout can pass in either paint order because
            // the even-odd host zone does not paint inside its own cutout. This assertion is
            // the only check in this test that fails when SVG paint order is wrong.
            even_odd_host_painted_before_inner_pour(&svg, &p, &opts),
            "the host pour must be painted before the inner zone in the SVG"
        );
        assert!(
            svg_document_copper_at(&svg, &p, &opts, inside_cutout)?,
            "the inner zone stays copper in the exported SVG paint order"
        );
        Ok(())
    }

    #[test]
    fn a_poured_zone_keeps_a_copper_island_inside_a_hole() -> Result<(), String> {
        let hole = vec![
            Point::new(27.0, 8.0),
            Point::new(39.0, 8.0),
            Point::new(39.0, 22.0),
            Point::new(27.0, 22.0),
            Point::new(27.0, 8.0),
        ];
        let mut p = Project::default();
        p.board.width = 40.0;
        p.board.height = 30.0;
        p.nets.push(Net {
            id: 1,
            name: "GND".into(),
            ..Default::default()
        });
        p.nets.push(Net {
            id: 2,
            name: "SIG".into(),
            ..Default::default()
        });
        let mut inner = CopperZone {
            id: 10,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(29.0, 11.0),
                Point::new(37.0, 11.0),
                Point::new(37.0, 19.0),
                Point::new(29.0, 19.0),
                Point::new(29.0, 11.0),
            ],
            cutouts: vec![],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: Some(pcbcraft_doc::ZonePour {
                islands: pcbcraft_doc::ZoneIslands::Keep,
                ..Default::default()
            }),
        };
        inner.outline = vec![
            Point::new(30.0, 12.0),
            Point::new(36.0, 12.0),
            Point::new(36.0, 18.0),
            Point::new(30.0, 18.0),
            Point::new(30.0, 12.0),
        ];
        p.board.zones.push(inner);
        p.board.zones.push(CopperZone {
            id: 11,
            net: 1,
            layer: Layer::Front,
            outline: vec![
                Point::new(0.0, 0.0),
                Point::new(40.0, 0.0),
                Point::new(40.0, 30.0),
                Point::new(0.0, 30.0),
                Point::new(0.0, 0.0),
            ],
            cutouts: vec![hole.clone()],
            filled: true,
            kind: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
            pour: None,
        });
        p.board.tracks.push(Track {
            id: 30,
            net: 2,
            start: Point::new(30.0, 15.0),
            end: Point::new(36.0, 15.0),
            width: 0.5,
            layer: Layer::Front,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.board.tracks.push(Track {
            id: 31,
            net: 2,
            start: Point::new(35.0, 8.0),
            end: Point::new(35.0, 22.0),
            width: 1.0,
            layer: Layer::Front,
            arc: None,
            preserved: pcbcraft_doc::PreservedSource::default(),
        });
        p.validate()?;
        let inner = &p.board.zones[0];
        let fill = zone_fill(&p, inner)?;
        let island = Point::new(31.5, 16.5);
        assert!(
            point_in_polygon(island, &hole),
            "the island sits inside the host zone cutout hole"
        );
        assert!(fill.contains(island), "the island stays part of the pour");
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        assert!(
            pixel_at_board(&img, &p, &opts, island) < 128,
            "the island renders as copper"
        );
        let hole_bare = Point::new(28.0, 10.0);
        assert!(
            pixel_at_board(&img, &p, &opts, hole_bare) >= 128,
            "the host zone cutout stays bare away from the inner pour"
        );
        let svg = raster_svg(&p, &opts)?;
        assert!(
            !even_odd_svg_has_redundant_white_hole_paths(&svg),
            "island pours must not paint white paths over even-odd holes"
        );
        assert_copper_matches_between_png_and_emitted_svg(
            &img,
            &svg,
            &p,
            &opts,
            island,
            "the copper island",
        )?;
        assert!(
            !svg_document_copper_at(&svg, &p, &opts, hole_bare)?,
            "the host zone cutout stays bare in SVG export away from the inner pour"
        );
        Ok(())
    }

    #[test]
    fn a_copper_layer_without_a_zone_uses_only_pad_shapes() -> Result<(), String> {
        let p = pad_project(10.0)?;
        let collected = layer_shapes(&p, FabLayer::CopperTop)?;
        let polys = collected
            .shapes
            .iter()
            .filter(|s| matches!(s, Shape::Polygon(_, _)))
            .count();
        assert_eq!(polys, 1, "one pad polygon and no pour regions");
        let opts = base_opts(FabLayer::CopperTop);
        let raster = layer_raster(&p, &opts)?;
        let RasterPixels::Grey(img) = raster.pixels else {
            return Err("expected grey".into());
        };
        let (min_x, max_x) = count_ink_run(&img);
        let width = max_x.saturating_sub(min_x) + 1;
        assert!(
            (393..=395).contains(&width),
            "pad width in pixels was {width}"
        );
        let fp = &p.board.footprints[0];
        let pad = &fp.pads[0];
        assert!(
            pixel_at_board(&img, &p, &opts, fp.pad_world_position(pad)) < 128,
            "the pad centre renders as copper"
        );
        assert!(
            pixel_at_board(&img, &p, &opts, Point::new(2.0, 2.0)) >= 128,
            "areas away from the pad stay clear"
        );
        let dark = img.pixels().filter(|px| px.0[0] < 128).count() as u64;
        let total = u64::from(img.width()) * u64::from(img.height());
        assert!(
            dark * 20 < total,
            "copper should cover only the pad, not a pour"
        );
        Ok(())
    }

    #[test]
    fn raster_job_pngs_start_with_the_png_signature() -> Result<(), String> {
        let p = pad_project(4.0)?;
        let files = raster_job_pngs(&p)?;
        assert_eq!(files.len(), 6);
        const SIG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
        for (name, bytes) in &files {
            assert!(name.ends_with(".png"), "{name}");
            assert!(bytes.starts_with(&SIG), "{name} should be a PNG");
        }
        Ok(())
    }
}
