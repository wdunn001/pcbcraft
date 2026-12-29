//! Scope import and export skeleton tests for SIM-3-14 and SIM-3-15.

use pcbcraft_io::{ScopePngOptions, import_capture, render_scope_png, write_scope_csv};

#[test]
#[ignore = "built in SIM-3-14, #537"]
fn scope_csv_columns() -> Result<(), String> {
    write_scope_csv(
        &["time_s", "ch1_v"],
        &[vec![0.0, 0.0], vec![1e-6, 1.0], vec![2e-6, 0.0]],
    )?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-14, #537"]
fn scope_png_is_deterministic() -> Result<(), String> {
    render_scope_png(
        &["time_s", "ch1_v"],
        &[vec![0.0, 0.0], vec![1e-6, 1.0], vec![2e-6, 0.0]],
        ScopePngOptions {
            width_px: 800,
            height_px: 480,
        },
    )?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-15, #538"]
fn import_capture_one_channel() -> Result<(), String> {
    import_capture("time_s,ch1_v\n0,0\n1e-6,1\n2e-6,0\n")?;
    Ok(())
}
