//! IPC-style land pattern generation into [`FootprintDefinition`].
//!
//! # Rules
//! - [`LandPatternParams`] dimensions are millimetres unless a family derives pad size from pitch.
//! - Density follows IPC-7351B levels on [`LandPatternDensity`].
//! - `generate_footprint` validates the result before returning.
//! - Leaded and no lead packages are laid out in crates/library/src/footprint_generate/leaded.rs.
//! - Courtyard growth for generators lives in crates/library/src/footprint_generate/courtyard.rs.
//!
//! # Dependencies
//! - crates/library/src/lib.rs [`FootprintDefinition`], [`FootprintPad`], [`Graphic`]
//! - crates/geom/src/lib.rs [`Point`]
use crate::{Drill, FootprintDefinition, FootprintPad, Graphic};
use pcbcraft_geom::Point;
use serde::{Deserialize, Serialize};

mod courtyard;
mod leaded;

pub(crate) use courtyard::expand_courtyard_to_fit;

const COURTYARD_LAYER: &str = "pcbcraft.courtyard";
const SILK_LAYER: &str = "F.SilkS";
const FAB_LAYER: &str = "F.Fab";
const CHIP_ROUNDRECT: f64 = 0.244;
const GRID_MM: f64 = 0.01;
// IPC-7351 fabrication text prefix for moulded polarised chip capacitors (unpolarised uses CAPC).
const MOLDED_POLARISED_CAP_FAB_PREFIX: &str = "CAPMP";

/// Land pattern density level (IPC-7351B) governs clearance, pad size and silk stroke.
///
/// # Rules
/// - Most (A): loosest layout, largest courtyard margin of 0.50 mm
/// - Nominal (B): standard production layout
/// - Least (C): densest layout, smallest courtyard margin of 0.10 mm
///
/// # Do not
/// - Change density constants without IPC-7351B reference update
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LandPatternDensity {
    /// Level A (most): loosest layout and largest courtyard excess.
    Most,
    /// Level B (nominal): default production layout.
    Nominal,
    /// Level C (least): densest layout and smallest courtyard margin.
    Least,
}

impl LandPatternDensity {
    /// Parses a land pattern density letter or word (`a`/`m`/`most`, `b`/`n`/`nominal`, `c`/`l`/`least`).
    ///
    /// # Rules
    /// - Case-insensitive, whitespace trimmed; anything else returns `None`.
    pub fn parse(level: &str) -> Option<Self> {
        match level.trim().to_ascii_lowercase().as_str() {
            "a" | "m" | "most" => Some(Self::Most),
            "b" | "n" | "nominal" => Some(Self::Nominal),
            "c" | "l" | "least" => Some(Self::Least),
            _ => None,
        }
    }

    /// Single-letter IPC suffix (`M`, `N`, or `L`) appended to suggested footprint names.
    pub fn suffix(self) -> char {
        match self {
            Self::Most => 'M',
            Self::Nominal => 'N',
            Self::Least => 'L',
        }
    }

    fn courtyard_excess(self) -> f64 {
        match self {
            Self::Most => 0.50,
            Self::Nominal => 0.25,
            Self::Least => 0.10,
        }
    }

    fn silk_stroke(self) -> f64 {
        match self {
            Self::Most => 0.15,
            Self::Nominal => 0.127,
            Self::Least => 0.10,
        }
    }
}

/// Bounded numeric inputs shared across package families.
///
/// # Rules
/// - All dimensions are in millimetres
/// - Fields are validated by the generator before use
/// - Unknown fields cause a parse error (deny_unknown_fields)
///
/// # Dependencies
/// - crates/library/src/footprint_generate.rs
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandPatternParams {
    /// Footprint name (1 to 256 characters); copied onto the generated definition.
    pub name: String,
    /// Optional library description; applied only when non-empty.
    #[serde(default)]
    pub description: String,
    /// Optional search keywords; applied only when non-empty.
    #[serde(default)]
    pub keywords: String,
    /// Centre-to-centre pin or ball pitch in millimetres (gull-wing, headers, grid arrays, and similar).
    pub pitch: f64,
    /// Number of signal pins or balls when the family numbers pads sequentially.
    pub pin_count: u32,
    /// Package body length in millimetres (fab outline and pitch-derived families).
    pub body_length: f64,
    /// Package body width in millimetres (fab outline and row spacing).
    pub body_width: f64,
    /// Row spacing for DIP and two row families; the lead span, tip to tip, for SOT, SOIC, TSSOP, SSOP,
    /// MSOP and QFP. Millimetres; defaults when zero.
    #[serde(default)]
    pub row_spacing: f64,
    /// Terminal or pad width in millimetres; optional with family-specific defaults when zero.
    #[serde(default)]
    pub lead_width: f64,
    /// Pad extent along the lead in millimetres for SOIC gull-wing rows; optional when zero.
    #[serde(default)]
    pub pad_length: f64,
    /// Lead or ball diameter in millimetres for through-hole drills and BGA balls; optional when zero.
    #[serde(default)]
    pub lead_diameter: f64,
    /// Ball or land grid row count for BGA and LGA families.
    #[serde(default)]
    pub grid_rows: u32,
    /// Ball or land grid column count for BGA and LGA families.
    #[serde(default)]
    pub grid_cols: u32,
    /// Exposed thermal pad side in millimetres for QFN; derived from the body when zero.
    #[serde(default)]
    pub thermal_size: f64,
    /// Pad number for single-pad families such as test points; defaults to `1`.
    #[serde(default)]
    pub pad_number: String,
}

/// Generate a footprint from an IPC-7351B land pattern family.
///
/// # Rules
/// - Density governs courtyard clearance and silk stroke
/// - All package dimensions are validated before generation
/// - The resulting footprint is validated and must pass
///
/// # Dependencies
/// - crates/library/src/footprint_generate.rs [`LandPatternParams`]
/// - crates/library/src/lib.rs [`FootprintDefinition`]
///
/// # Do not
/// - Change density constants without IPC-7351B reference update
pub fn generate_footprint(
    family: &str,
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    if params.name.is_empty() || params.name.len() > 256 {
        return Err("footprint name must be 1 to 256 characters".into());
    }
    let mut def = match family {
        "chip_2terminal" => chip_two_terminal(density, params)?,
        "tantalum_molded" => tantalum_molded(density, params)?,
        "sot" => leaded::sot(density, params)?,
        "soic" => leaded::soic(density, params)?,
        "qfp" => leaded::qfp(density, params)?,
        "qfn" => leaded::qfn(density, params)?,
        "bga" => bga(density, params)?,
        "dip" => leaded::dip(density, params)?,
        "header_single" => header_single(density, params)?,
        "header_double" => header_double(density, params)?,
        "smt_dual_row" => smt_dual_row(density, params)?,
        "radial" => radial(density, params)?,
        "axial" => axial(density, params)?,
        "tssop" | "ssop" | "msop" => leaded::tssop(family, density, params)?,
        "dfn" => leaded::dfn(density, params)?,
        "lga" => lga(density, params)?,
        "sod" => sod(density, params)?,
        "sod_tvs" => sod_tvs(density, params)?,
        "to_single" => to_single(density, params)?,
        "test_point_smd" => test_point_smd(density, params)?,
        "test_point_thru" => test_point_thru(density, params)?,
        _ => return Err(format!("unknown land pattern family {family}")),
    };
    def.name = params.name.clone();
    if !params.description.is_empty() {
        def.description = params.description.clone();
    }
    if !params.keywords.is_empty() {
        def.keywords = params.keywords.clone();
    }
    def.validate().map_err(|e| e.to_string())?;
    Ok(def)
}

fn require_finite_positive(value: f64, label: &str) -> Result<f64, String> {
    if !value.is_finite() || value <= 0.0 || value > 500.0 {
        return Err(format!(
            "{label} must be a finite positive number up to 500 mm"
        ));
    }
    Ok(value)
}

fn require_pin_count(count: u32, min: u32, max: u32, label: &str) -> Result<u32, String> {
    if count < min || count > max {
        return Err(format!("{label} must be between {min} and {max}"));
    }
    Ok(count)
}

/// IPC-7351 nominal land pattern for molded chip tantalum cases A to D.
///
/// # Rules
/// - Pad centres and sizes follow [`tantalum_nominal_pads`], checked against reference footprints in tests.
/// - Fabrication text uses prefix `CAPMP` for moulded polarised chip capacitors, not `RESC` or unpolarised `CAPC`.
/// - The height field after `X` is body height in hundredths of a millimetre for A to D.
///
/// # Dependencies
/// - crates/library/src/footprint_generate.rs [`LandPatternParams`], [`base_footprint`]
fn tantalum_molded(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let (center_x, pad_l, pad_w, roundrect) = tantalum_nominal_pads(body_l, body_w)?;
    let height_hundredths = tantalum_molded_height_hundredths(body_l, body_w)?;
    let excess = density.courtyard_excess();
    let half_x = center_x + pad_l / 2.0 + excess;
    let half_y = pad_w / 2.0 + excess;
    let pads = vec![
        smd_roundrect("1", -center_x, 0.0, pad_l, pad_w, roundrect),
        smd_roundrect("2", center_x, 0.0, pad_l, pad_w, roundrect),
    ];
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "{prefix}{metric}X{height_hundredths:02}{density}",
            prefix = MOLDED_POLARISED_CAP_FAB_PREFIX,
            metric = metric_code(body_l, body_w),
            height_hundredths = height_hundredths,
            density = density.suffix()
        ),
    ))
}

/// Nominal body height for molded tantalum cases A to D, in hundredths of a millimetre.
///
/// EIA height suffixes are tenths of a millimetre; nominal cases 3216-18 through 7343-31
/// map to 180, 210, 280 and 310 hundredths. See IPC-7351B molded polarized naming.
fn tantalum_molded_height_hundredths(body_l: f64, body_w: f64) -> Result<u32, String> {
    const EPS: f64 = 0.05;
    let near = |a: f64, b: f64| (a - b).abs() <= EPS;
    if near(body_l, 3.2) && near(body_w, 1.6) {
        Ok(180)
    } else if near(body_l, 3.5) && near(body_w, 2.8) {
        Ok(210)
    } else if near(body_l, 6.0) && near(body_w, 3.2) {
        Ok(280)
    } else if near(body_l, 7.3) && near(body_w, 4.3) {
        Ok(310)
    } else {
        Err(format!(
            "body {body_l} x {body_w} mm is not a supported tantalum molded case"
        ))
    }
}

/// Nominal pad geometry for molded tantalum cases A to D (millimetres).
///
/// Source: reference footprints `crates/library/tests/fixtures/tantalum_molded_reference_case_a.kicad_mod`
/// through `_case_d.kicad_mod` (community molded tantalum collection, revision in ATTRIBUTION.md).
/// Values below are IPC-7351B density level B nominal lands on the generator grid. Each row differs
/// from those reference pad sizes where this generator applies a 0.25 mm roundrect radius from
/// pad length and width instead of the reference shorter side only.
/// Fabrication labels at nominal density: CAPMP03200160X180N (case A, EIA 3216-18),
/// CAPMP03500280X210N (case B, 3528-21), CAPMP06000320X280N (case C, 6032-28),
/// CAPMP07300430X310N (case D, 7343-31). Returns pad centre offset along body length, pad length
/// (x size), pad width (y size), and roundrect corner ratio.
///
/// # Rules
/// - Body length and width must match one supported EIA metric row within 0.05 mm.
///
/// # Dependencies
/// - crates/library/src/footprint_generate.rs [`tantalum_molded`]
fn tantalum_nominal_pads(body_l: f64, body_w: f64) -> Result<(f64, f64, f64, f64), String> {
    const EPS: f64 = 0.05;
    let near = |a: f64, b: f64| (a - b).abs() <= EPS;
    if near(body_l, 3.2) && near(body_w, 1.6) {
        Ok((1.35, 1.4, 1.35, 0.185185)) // CAPMP03200160X180N; differs from reference case A pads
    } else if near(body_l, 3.5) && near(body_w, 2.8) {
        Ok((1.5375, 1.325, 2.35, 0.188679)) // CAPMP03500280X210N; differs from reference case B pads
    } else if near(body_l, 6.0) && near(body_w, 3.2) {
        Ok((2.4625, 2.075, 2.35, 0.120482)) // CAPMP06000320X280N; differs from reference case C pads
    } else if near(body_l, 7.3) && near(body_w, 4.3) {
        Ok((3.1125, 2.075, 2.55, 0.120482)) // CAPMP07300430X310N; differs from reference case D pads
    } else {
        Err(format!(
            "body {body_l} x {body_w} mm is not a supported tantalum molded case"
        ))
    }
}

fn chip_two_terminal(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let scale_l = body_l / 2.0;
    let scale_w = body_w / 1.25;
    let pad_l = 1.025 * scale_l;
    let pad_w = 1.4 * scale_w;
    let center_x = 0.9125 * scale_l;
    let excess = density.courtyard_excess();
    let half_x = center_x + pad_l / 2.0 + excess;
    let half_y = pad_w / 2.0 + excess;
    let pads = vec![
        smd_roundrect("1", -center_x, 0.0, pad_l, pad_w, CHIP_ROUNDRECT),
        smd_roundrect("2", center_x, 0.0, pad_l, pad_w, CHIP_ROUNDRECT),
    ];
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "RESC{metric}X70{density}",
            metric = metric_code(body_l, body_w),
            density = density.suffix()
        ),
    ))
}

fn bga(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let rows = require_pin_count(params.grid_rows.max(1), 1, 40, "grid rows")?;
    let cols = require_pin_count(params.grid_cols.max(1), 1, 40, "grid columns")?;
    let ball = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "ball diameter")?
    } else {
        pitch * 0.6
    };
    let span_x = (cols as f64 - 1.0) * pitch;
    let span_y = (rows as f64 - 1.0) * pitch;
    let mut pads = Vec::new();
    let mut number = 1_u32;
    for row in 0..rows {
        for col in 0..cols {
            let x = -span_x / 2.0 + col as f64 * pitch;
            let y = -span_y / 2.0 + row as f64 * pitch;
            pads.push(smd_circle(&number.to_string(), x, y, ball));
            number += 1;
        }
    }
    let body_l = span_x + pitch;
    let body_w = span_y + pitch;
    let excess = density.courtyard_excess().max(1.0);
    let (half_x, half_y) = bounds_from_pads(&pads, excess);
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "BGA{pitch_mm}_{cols}x{rows}{density}",
            pitch_mm = pitch_mils(pitch),
            cols = cols,
            rows = rows,
            density = density.suffix()
        ),
    ))
}

fn header_single(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 1, 40, "pin count")?;
    let span = (count as f64 - 1.0) * pitch;
    let pad = if params.lead_width > 0.0 {
        require_finite_positive(params.lead_width, "lead width")?
    } else {
        1.7
    };
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        1.0
    };
    let mut pads = Vec::new();
    for i in 0..count {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(th_pad(&(i + 1).to_string(), x, 0.0, pad, drill));
    }
    let body_l = span + pitch;
    let body_w = pitch * 2.0;
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "HDR1X{count}{density}",
            count = count,
            density = density.suffix()
        ),
    ))
}

fn header_double(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 2, 80, "pin count")?;
    if !count.is_multiple_of(2) {
        return Err("double-row header pin count must be even".into());
    }
    let per_row = count / 2;
    let row_spacing = if params.row_spacing > 0.0 {
        require_finite_positive(params.row_spacing, "row spacing")?
    } else {
        2.54
    };
    let span = (per_row as f64 - 1.0) * pitch;
    let pad = if params.lead_width > 0.0 {
        require_finite_positive(params.lead_width, "lead width")?
    } else {
        1.7
    };
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        1.0
    };
    let mut pads = Vec::new();
    for i in 0..per_row {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(th_pad(
            &(2 * i + 1).to_string(),
            x,
            -row_spacing / 2.0,
            pad,
            drill,
        ));
    }
    for i in 0..per_row {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(th_pad(
            &(2 * i + 2).to_string(),
            x,
            row_spacing / 2.0,
            pad,
            drill,
        ));
    }
    let body_l = span + pitch;
    let body_w = row_spacing + pitch;
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "HDR2X{count}{density}",
            count = count,
            density = density.suffix()
        ),
    ))
}

fn smt_dual_row(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 2, 600, "pin count")?;
    if !count.is_multiple_of(2) {
        return Err("dual-row SMT pin count must be even".into());
    }
    let per_row = count / 2;
    let row_spacing = require_finite_positive(params.row_spacing, "row spacing")?;
    let pad_w = if params.lead_width > 0.0 {
        require_finite_positive(params.lead_width, "lead width")?
    } else {
        pitch * 0.6
    };
    let pad_l = if params.body_length > 0.0 {
        require_finite_positive(params.body_length, "pad length")?
    } else {
        pitch * 1.3
    };
    let span = (per_row as f64 - 1.0) * pitch;
    let mut pads = Vec::new();
    for i in 0..per_row {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(smd_roundrect(
            &(i + 1).to_string(),
            x,
            -row_spacing / 2.0,
            pad_l,
            pad_w,
            0.25,
        ));
    }
    for i in 0..per_row {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(smd_roundrect(
            &(per_row + i + 1).to_string(),
            x,
            row_spacing / 2.0,
            pad_l,
            pad_w,
            0.25,
        ));
    }
    let body_l = span + pitch;
    let body_w = row_spacing + pad_w;
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "SMT2X{count}P{pitch}{density}",
            count = count,
            pitch = pitch_mils(pitch),
            density = density.suffix()
        ),
    ))
}

fn test_point_pad_number(params: &LandPatternParams) -> Result<String, String> {
    let n = params.pad_number.trim();
    if n.is_empty() {
        return Ok("1".into());
    }
    if n.len() > 32 {
        return Err("pad number must be 1 to 32 characters".into());
    }
    Ok(n.to_owned())
}

/// Round surface-mount test pad: mask opening and no paste.
fn test_point_smd(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let diameter = require_finite_positive(params.body_length, "pad diameter")?;
    if !(0.3..=5.0).contains(&diameter) {
        return Err("pad diameter must be 0.3 to 5.0 mm".into());
    }
    let pad_number = test_point_pad_number(params)?;
    let mut pad = smd_circle(&pad_number, 0.0, 0.0, diameter);
    pad.layers = vec!["F.Cu".into(), "F.Mask".into()];
    let silk_r = diameter / 2.0 + 0.35;
    let stroke = density.silk_stroke();
    let half = (diameter / 2.0 + density.courtyard_excess()).max(silk_r + stroke / 2.0);
    let graphics = vec![
        Graphic::Rectangle {
            start: Point::new(-half, -half),
            end: Point::new(half, half),
            width: 0.1,
            fill: String::new(),
            layer: COURTYARD_LAYER.to_owned(),
        },
        Graphic::Rectangle {
            start: Point::new(-diameter / 2.0, -diameter / 2.0),
            end: Point::new(diameter / 2.0, diameter / 2.0),
            width: 0.1,
            fill: String::new(),
            layer: FAB_LAYER.to_owned(),
        },
        Graphic::Circle {
            center: Point::new(0.0, 0.0),
            radius: silk_r,
            width: stroke,
            fill: String::new(),
            layer: SILK_LAYER.to_owned(),
        },
    ];
    Ok(FootprintDefinition {
        name: String::new(),
        description: "Round test pad for in-circuit probing".into(),
        keywords: "test point generic".into(),
        pads: vec![pad],
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    })
}

/// Round plated through-hole test pad.
fn test_point_thru(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "drill diameter")?
    } else {
        require_finite_positive(params.body_length, "drill diameter")?
    };
    if !(0.3..=3.0).contains(&drill) {
        return Err("drill diameter must be 0.3 to 3.0 mm".into());
    }
    let annular = (drill + 0.6).min(drill * 2.0 + 0.2);
    let pad_number = test_point_pad_number(params)?;
    let pad = th_pad(&pad_number, 0.0, 0.0, annular, drill);
    let silk_r = annular / 2.0 + 0.2;
    let stroke = density.silk_stroke();
    let half = (annular / 2.0 + density.courtyard_excess()).max(silk_r + stroke / 2.0);
    let graphics = vec![
        Graphic::Rectangle {
            start: Point::new(-half, -half),
            end: Point::new(half, half),
            width: 0.1,
            fill: String::new(),
            layer: COURTYARD_LAYER.to_owned(),
        },
        Graphic::Rectangle {
            start: Point::new(-annular / 2.0, -annular / 2.0),
            end: Point::new(annular / 2.0, annular / 2.0),
            width: 0.1,
            fill: String::new(),
            layer: FAB_LAYER.to_owned(),
        },
        Graphic::Circle {
            center: Point::new(0.0, 0.0),
            radius: silk_r,
            width: stroke,
            fill: String::new(),
            layer: SILK_LAYER.to_owned(),
        },
    ];
    Ok(FootprintDefinition {
        name: String::new(),
        description: "Through-hole test pad for in-circuit probing".into(),
        keywords: "test point generic".into(),
        pads: vec![pad],
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    })
}

fn radial(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let pad = 1.8;
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        0.8
    };
    let half = pitch / 2.0;
    let pads = vec![
        th_pad("1", -half, 0.0, pad, drill),
        th_pad("2", half, 0.0, pad, drill),
    ];
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "RAD{pitch_mm}{density}",
            pitch_mm = pitch_mils(pitch),
            density = density.suffix()
        ),
    ))
}

fn axial(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let pad = 1.8;
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        0.8
    };
    let half = pitch / 2.0;
    let pads = vec![
        th_pad("1", -half, 0.0, pad, drill),
        th_pad("2", half, 0.0, pad, drill),
    ];
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "AXL{pitch_mm}{density}",
            pitch_mm = pitch_mils(pitch),
            density = density.suffix()
        ),
    ))
}

fn lga(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let rows = require_pin_count(params.grid_rows.max(1), 1, 40, "grid rows")?;
    let cols = require_pin_count(params.grid_cols.max(1), 1, 40, "grid columns")?;
    let pad = if params.lead_width > 0.0 {
        optional_lead_width(params, pitch * 0.45)?
    } else {
        pitch * 0.45
    };
    let span_x = (cols as f64 - 1.0) * pitch;
    let span_y = (rows as f64 - 1.0) * pitch;
    let mut pads = Vec::new();
    let mut number = 1_u32;
    for row in 0..rows {
        for col in 0..cols {
            let x = -span_x / 2.0 + col as f64 * pitch;
            let y = -span_y / 2.0 + row as f64 * pitch;
            pads.push(smd_rect(&number.to_string(), x, y, pad, pad));
            number += 1;
        }
    }
    let body_l = if params.body_length > 0.0 {
        require_finite_positive(params.body_length, "body length")?
    } else {
        span_x + pitch
    };
    let body_w = if params.body_width > 0.0 {
        require_finite_positive(params.body_width, "body width")?
    } else {
        span_y + pitch
    };
    let excess = density.courtyard_excess().max(0.5);
    let (half_x, half_y) = bounds_from_pads(&pads, excess);
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "LGA{pitch_mm}_{cols}x{rows}{density}",
            pitch_mm = pitch_mils(pitch),
            cols = cols,
            rows = rows,
            density = density.suffix()
        ),
    ))
}

fn sod(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let pad_l = optional_lead_width(params, body_l * 0.45)?;
    let pad_w = body_w * 0.85;
    let inset = (body_l - pad_l) / 2.0;
    let pads = vec![
        smd_roundrect("1", -inset, 0.0, pad_l, pad_w, 0.25),
        smd_roundrect("2", inset, 0.0, pad_l, pad_w, 0.25),
    ];
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "SOD{metric}{density}",
            metric = metric_code(body_l, body_w),
            density = density.suffix()
        ),
    ))
}

/// Two-terminal SOD land with explicit pad pitch from the package drawing.
fn sod_tvs(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let body_l = require_finite_positive(params.body_length, "body length")?;
    let body_w = require_finite_positive(params.body_width, "body width")?;
    let pitch = require_finite_positive(params.pitch, "terminal pitch")?;
    let pad_l = optional_lead_width(params, body_l * 0.45)?;
    let pad_w = if params.row_spacing > 0.0 {
        require_finite_positive(params.row_spacing, "terminal breadth")?
    } else {
        body_w * 0.85
    };
    let half_sep = pitch / 2.0;
    let pads = vec![
        smd_roundrect("1", -half_sep, 0.0, pad_l, pad_w, 0.25),
        smd_roundrect("2", half_sep, 0.0, pad_l, pad_w, 0.25),
    ];
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "SOD{metric}{density}",
            metric = metric_code(body_l, body_w),
            density = density.suffix()
        ),
    ))
}

fn to_single(
    density: LandPatternDensity,
    params: &LandPatternParams,
) -> Result<FootprintDefinition, String> {
    let pitch = require_finite_positive(params.pitch, "pitch")?;
    let count = require_pin_count(params.pin_count, 2, 7, "pin count")?;
    let span = (count as f64 - 1.0) * pitch;
    let pad = 1.8;
    let drill = if params.lead_diameter > 0.0 {
        require_finite_positive(params.lead_diameter, "lead diameter")?
    } else {
        1.0
    };
    let mut pads = Vec::new();
    for i in 0..count {
        let x = -span / 2.0 + i as f64 * pitch;
        pads.push(th_pad(&(i + 1).to_string(), x, 0.0, pad, drill));
    }
    let body_l = if params.body_length > 0.0 {
        require_finite_positive(params.body_length, "body length")?
    } else {
        span + pitch
    };
    let body_w = if params.body_width > 0.0 {
        require_finite_positive(params.body_width, "body width")?
    } else {
        pitch * 3.0
    };
    let (half_x, half_y) = bounds_from_pads(&pads, density.courtyard_excess());
    Ok(base_footprint(
        density,
        pads,
        body_l,
        body_w,
        half_x,
        half_y,
        format!(
            "TO{pins}P{pitch_mm}{density}",
            pins = count,
            pitch_mm = pitch_mils(pitch),
            density = density.suffix()
        ),
    ))
}

fn optional_lead_width(params: &LandPatternParams, default: f64) -> Result<f64, String> {
    if params.lead_width > 0.0 {
        require_finite_positive(params.lead_width, "terminal width")
    } else {
        Ok(default)
    }
}

fn optional_pad_length(params: &LandPatternParams, default: f64) -> Result<f64, String> {
    if params.pad_length > 0.0 {
        require_finite_positive(params.pad_length, "pad length")
    } else {
        Ok(default)
    }
}

pub(crate) fn base_footprint(
    density: LandPatternDensity,
    pads: Vec<FootprintPad>,
    body_l: f64,
    body_w: f64,
    half_x: f64,
    half_y: f64,
    suggested_name: String,
) -> FootprintDefinition {
    let stroke = density.silk_stroke();
    let fab_half_l = body_l / 2.0;
    let fab_half_w = body_w / 2.0;
    let pad_reach = max_pad_reach(&pads);
    let silk_y = pad_reach + 0.25 + stroke;
    let pin1_x = -fab_half_l - stroke * 4.0;
    let pin1_y = -fab_half_w - stroke * 4.0;
    let excess = density.courtyard_excess();
    let art_margin = stroke * 6.0;
    let half_x = snap_grid(
        half_x
            .max(pad_reach + excess)
            .max(fab_half_l + art_margin + excess),
    );
    let half_y = snap_grid(
        half_y
            .max(pad_reach + excess)
            .max(fab_half_w + art_margin + excess)
            .max(silk_y + stroke + excess),
    );
    let mut graphics = vec![
        Graphic::Rectangle {
            start: Point::new(-half_x, -half_y),
            end: Point::new(half_x, half_y),
            width: 0.1,
            fill: String::new(),
            layer: COURTYARD_LAYER.to_owned(),
        },
        Graphic::Rectangle {
            start: Point::new(-fab_half_l, -fab_half_w),
            end: Point::new(fab_half_l, fab_half_w),
            width: 0.1,
            fill: String::new(),
            layer: FAB_LAYER.to_owned(),
        },
        Graphic::Line {
            start: Point::new(-fab_half_l * 0.5, -silk_y),
            end: Point::new(fab_half_l * 0.5, -silk_y),
            width: stroke,
            layer: SILK_LAYER.to_owned(),
        },
        Graphic::Line {
            start: Point::new(-fab_half_l * 0.5, silk_y),
            end: Point::new(fab_half_l * 0.5, silk_y),
            width: stroke,
            layer: SILK_LAYER.to_owned(),
        },
        Graphic::Circle {
            center: Point::new(pin1_x, pin1_y),
            radius: stroke * 1.5,
            width: stroke,
            fill: String::new(),
            layer: SILK_LAYER.to_owned(),
        },
    ];
    if suggested_name.len() <= 256 {
        graphics.push(Graphic::Text {
            position: Point::new(0.0, fab_half_w + stroke * 4.0),
            angle: 0.0,
            text: suggested_name,
            size: Point::new(0.5, 0.5),
            layer: FAB_LAYER.to_owned(),
        });
    }
    FootprintDefinition {
        name: String::new(),
        description: "Generated land pattern".into(),
        keywords: String::new(),
        pads,
        graphics,
        model: None,
        rules: None,
        box_body: None,
        source: None,
        raw_source: String::new(),
        unsupported: vec![],
        retained: vec![],
    }
}

fn max_pad_reach(pads: &[FootprintPad]) -> f64 {
    let mut reach = 0.0_f64;
    for pad in pads {
        let hx = pad.size.x / 2.0;
        let hy = pad.size.y / 2.0;
        let (c, s) = (
            pad.rotation.to_radians().cos(),
            pad.rotation.to_radians().sin(),
        );
        let reach_x = (hx * c).abs() + (hy * s).abs();
        let reach_y = (hx * s).abs() + (hy * c).abs();
        reach = reach.max(pad.position.y.abs() + reach_y);
        reach = reach.max(pad.position.x.abs() + reach_x);
    }
    reach
}

pub(crate) fn bounds_from_pads(pads: &[FootprintPad], excess: f64) -> (f64, f64) {
    let mut min_x = f64::MAX;
    let mut min_y = f64::MAX;
    let mut max_x = f64::MIN;
    let mut max_y = f64::MIN;
    for pad in pads {
        let hx = pad.size.x / 2.0;
        let hy = pad.size.y / 2.0;
        let (c, s) = (
            pad.rotation.to_radians().cos(),
            pad.rotation.to_radians().sin(),
        );
        let reach_x = (hx * c).abs() + (hy * s).abs();
        let reach_y = (hx * s).abs() + (hy * c).abs();
        min_x = min_x.min(pad.position.x - reach_x);
        min_y = min_y.min(pad.position.y - reach_y);
        max_x = max_x.max(pad.position.x + reach_x);
        max_y = max_y.max(pad.position.y + reach_y);
    }
    if min_x > max_x {
        return (1.0, 1.0);
    }
    (
        max_x.abs().max(min_x.abs()) + excess,
        max_y.abs().max(min_y.abs()) + excess,
    )
}

pub(crate) fn smd_roundrect(
    number: &str,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    ratio: f64,
) -> FootprintPad {
    FootprintPad {
        number: number.to_owned(),
        pad_type: "smd".into(),
        shape: "roundrect".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(w, h),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: Some(ratio),
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn smd_rect(number: &str, x: f64, y: f64, w: f64, h: f64) -> FootprintPad {
    FootprintPad {
        number: number.to_owned(),
        pad_type: "smd".into(),
        shape: "rect".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(w, h),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn smd_circle(number: &str, x: f64, y: f64, diameter: f64) -> FootprintPad {
    FootprintPad {
        number: number.to_owned(),
        pad_type: "smd".into(),
        shape: "circle".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(diameter, diameter),
        layers: vec!["F.Cu".into(), "F.Mask".into(), "F.Paste".into()],
        drill: None,
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

/// Move the generated silk pin 1 circle beside the pad numbered `1`.
///
/// # Rules
/// - No-op when no pad `1` or no silk marker circle exists.
/// - End-column pad `1`: mark outside the pad field at the row end, aligned with pad `1` on the cross axis.
/// - Middle-column pad `1`: mark across the row from pad `1`, outside the pad field on the cross axis.
///
/// # Dependencies
/// - crates/library/src/lib.rs `FootprintDefinition`, `Graphic`
///
/// # Do not
/// - Call before pad numbers are final.
pub fn align_pin1_silk_mark(fp: &mut FootprintDefinition) {
    let Some(pad1_pos) = fp
        .pads
        .iter()
        .find(|p| p.number.trim() == "1")
        .map(|p| p.position)
    else {
        return;
    };
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut cx = 0.0;
    let mut cy = 0.0;
    for pad in &fp.pads {
        let hx = pad.size.x * 0.5;
        let hy = pad.size.y * 0.5;
        min_x = min_x.min(pad.position.x - hx);
        max_x = max_x.max(pad.position.x + hx);
        min_y = min_y.min(pad.position.y - hy);
        max_y = max_y.max(pad.position.y + hy);
        cx += pad.position.x;
        cy += pad.position.y;
    }
    let count = fp.pads.len() as f64;
    cx /= count;
    cy /= count;
    let span_x = max_x - min_x;
    let span_y = max_y - min_y;
    const CLEARANCE: f64 = 0.35;
    const COL_EPS: f64 = 1e-6;
    let outward_x = if pad1_pos.x < cx { -1.0 } else { 1.0 };
    let row_along_x = span_x >= span_y;
    let mut columns: Vec<f64> = fp
        .pads
        .iter()
        .map(|p| {
            if row_along_x {
                p.position.x
            } else {
                p.position.y
            }
        })
        .collect();
    columns.sort_by(|a, b| a.total_cmp(b));
    columns.dedup_by(|a, b| (*a - *b).abs() < COL_EPS);
    let pad1_row = if row_along_x { pad1_pos.x } else { pad1_pos.y };
    let at_row_end = columns.len() <= 1
        || (pad1_row - columns[0]).abs() < COL_EPS
        || (pad1_row - columns[columns.len() - 1]).abs() < COL_EPS;
    for graphic in &mut fp.graphics {
        if let Graphic::Circle {
            center,
            radius,
            layer,
            ..
        } = graphic
            && layer == SILK_LAYER
            && *radius > 0.05
            && *radius < 2.0
        {
            let mark_r = *radius;
            let target = if row_along_x {
                if at_row_end {
                    let x = if outward_x < 0.0 {
                        min_x - CLEARANCE - mark_r
                    } else {
                        max_x + CLEARANCE + mark_r
                    };
                    Point::new(x, pad1_pos.y)
                } else {
                    let outward_y = if pad1_pos.y < cy { -1.0 } else { 1.0 };
                    let y = if outward_y < 0.0 {
                        min_y - CLEARANCE - mark_r
                    } else {
                        max_y + CLEARANCE + mark_r
                    };
                    Point::new(pad1_pos.x, y)
                }
            } else if at_row_end {
                let outward_y = if pad1_pos.y < cy { -1.0 } else { 1.0 };
                let y = if outward_y < 0.0 {
                    min_y - CLEARANCE - mark_r
                } else {
                    max_y + CLEARANCE + mark_r
                };
                Point::new(pad1_pos.x, y)
            } else {
                let x = if outward_x < 0.0 {
                    min_x - CLEARANCE - mark_r
                } else {
                    max_x + CLEARANCE + mark_r
                };
                Point::new(x, pad1_pos.y)
            };
            *center = target;
            return;
        }
    }
}

pub(crate) fn th_pad(number: &str, x: f64, y: f64, size: f64, drill: f64) -> FootprintPad {
    th_pad_sized(number, x, y, size, size, drill, drill)
}

/// Build a through-hole pad with independent copper size and round or slot drill.
pub(crate) fn th_pad_sized(
    number: &str,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    drill_w: f64,
    drill_h: f64,
) -> FootprintPad {
    let pad_w = width.max(drill_w);
    let pad_h = height.max(drill_h);
    let (dw, dh) = if drill_h > drill_w + 1e-9 {
        (drill_w, drill_h)
    } else {
        (drill_w, drill_w)
    };
    FootprintPad {
        number: number.to_owned(),
        pad_type: "thru_hole".into(),
        shape: "circle".into(),
        position: Point::new(x, y),
        rotation: 0.0,
        size: Point::new(pad_w, pad_h),
        layers: vec!["*.Cu".into(), "*.Mask".into()],
        drill: Some(Drill {
            size: Point::new(dw, dh),
            offset: Point::default(),
        }),
        roundrect_ratio: None,
        chamfer: None,
        polygon: vec![],
        raw_source: String::new(),
    }
}

fn metric_code(body_l: f64, body_w: f64) -> String {
    let l = (body_l * 100.0).round() as u32;
    let w = (body_w * 100.0).round() as u32;
    format!("{l:04}{w:04}")
}

fn pitch_mils(pitch: f64) -> String {
    let mils = (pitch / 0.0254).round() as u32;
    format!("{mils}")
}

fn snap_grid(value: f64) -> f64 {
    if !value.is_finite() {
        return value;
    }
    (value / GRID_MM).round() * GRID_MM
}
