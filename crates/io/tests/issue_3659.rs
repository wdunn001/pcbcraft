//! Regression checks for issue #3659: zone cutout raster behaviour stays in raster.rs tests.

#[test]
fn issue_3290_regression_file_is_gone() -> Result<(), String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/issue_3290.rs");
    if path.exists() {
        return Err(
            "crates/io/tests/issue_3290.rs must stay removed; assert zone cutout raster behaviour in raster.rs"
                .into(),
        );
    }
    Ok(())
}
