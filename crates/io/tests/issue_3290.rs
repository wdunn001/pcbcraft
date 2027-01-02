//! Regression checks for issue #3290: the zone cutout raster test keeps distinct assertions.

const SRC: &str = include_str!("../src/raster.rs");

const TEST_FN: &str = "fn a_zone_inside_a_larger_zones_cutout_still_rasterises_when_listed_first";

fn zone_cutout_test_body() -> Result<&'static str, String> {
    let start = SRC
        .find(TEST_FN)
        .ok_or("raster.rs is missing the zone cutout raster test")?;
    let after_fn = &SRC[start..];
    let next_test = after_fn[1..]
        .find("\n    #[test]")
        .map(|i| i + 1)
        .unwrap_or(after_fn.len());
    Ok(&after_fn[..next_test])
}

#[test]
fn redundant_png_svg_match_assert_eq_removed_from_zone_cutout_test() -> Result<(), String> {
    let body = zone_cutout_test_body()?;
    if body.contains("the inner zone matches between PNG and the SVG file") {
        return Err(
            "the zone cutout test must not repeat PNG versus SVG copper with assert_eq".into(),
        );
    }
    Ok(())
}

#[test]
fn zone_cutout_test_keeps_png_svg_paint_order_and_white_hole_assertions() -> Result<(), String> {
    let body = zone_cutout_test_body()?;
    let required = [
        "the inner zone stays visible after the host cutout is cleared",
        "nested pours must not paint white paths over even-odd holes",
        "the host pour must be painted before the inner zone in the SVG",
        "the inner zone stays copper in the exported SVG paint order",
    ];
    for msg in required {
        if !body.contains(msg) {
            return Err(format!(
                "the zone cutout raster test must still assert: {msg}"
            ));
        }
    }
    Ok(())
}
