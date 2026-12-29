use crate::{FootprintDefinition, PackageFamily, PackageKey};
use crate::{LandPatternDensity, LandPatternParams, generate_footprint};

/// Build a land pattern footprint from a package key and IPC density level.
pub fn generate_footprint_from_key(
    key: &PackageKey,
    density: LandPatternDensity,
    name: &str,
) -> Result<FootprintDefinition, String> {
    let family = match key.family {
        PackageFamily::Chip => "chip_2terminal",
        PackageFamily::Sot => "sot",
        PackageFamily::GullWing => "soic",
        PackageFamily::Qfn => "qfn",
        PackageFamily::Bga => "bga",
        PackageFamily::Dip => "dip",
        PackageFamily::PinHeader => "header_single",
        PackageFamily::Radial => "radial",
        PackageFamily::Axial => "axial",
        PackageFamily::Cylinder | PackageFamily::Unknown => {
            return Err("package family has no IPC land pattern generator".into());
        }
    };
    // A square gull wing package of 16 pins or more, under 1 mm pitch, is a QFP.
    let square = (key.body_length_mm - key.body_width_mm).abs() < 0.01;
    let family = if family == "soic" && square && key.pin_count >= 16 && key.pitch_mm < 1.0 {
        "qfp"
    } else {
        family
    };
    let mut params = LandPatternParams {
        name: name.to_owned(),
        description: String::new(),
        keywords: String::new(),
        pitch: key.pitch_mm,
        pin_count: key.pin_count,
        body_length: key.body_length_mm,
        body_width: key.body_width_mm,
        row_spacing: key.lead_span_mm,
        lead_width: 0.0,
        pad_length: 0.0,
        lead_diameter: 0.0,
        grid_rows: 0,
        grid_cols: 0,
        thermal_size: key.exposed_pad_mm,
        pad_number: String::new(),
    };
    if key.family == PackageFamily::Bga {
        let side = (key.pin_count as f64).sqrt().round() as u32;
        params.grid_rows = side;
        params.grid_cols = side;
        params.pin_count = side * side;
    }
    generate_footprint(family, density, &params)
}
