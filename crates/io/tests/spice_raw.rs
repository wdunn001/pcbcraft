//! SPICE raw result files: operating point, transient and AC fixtures.

use pcbcraft_io::{SpiceRawSample, read_spice_raw};

fn load(name: &str) -> Result<Vec<u8>, String> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/sim")
        .join(name);
    std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))
}

fn real(sample: SpiceRawSample) -> Result<f64, String> {
    match sample {
        SpiceRawSample::Real(v) => Ok(v),
        SpiceRawSample::Complex { .. } => Err("expected a real sample".to_string()),
    }
}

fn complex(sample: SpiceRawSample) -> Result<(f64, f64), String> {
    match sample {
        SpiceRawSample::Complex { re, im } => Ok((re, im)),
        SpiceRawSample::Real(_) => Err("expected a complex sample".to_string()),
    }
}

fn assert_plot_matches(bytes: &[u8], plot_name: &str, complex: bool) -> Result<(), String> {
    let plot = read_spice_raw(bytes)?;
    if plot.plot_name != plot_name {
        return Err(format!(
            "plot name {:?} not {:?}",
            plot.plot_name, plot_name
        ));
    }
    if plot.complex != complex {
        return Err(format!("complex flag {} wanted {complex}", plot.complex));
    }
    Ok(())
}

#[test]
fn an_operating_point_reads_back() -> Result<(), String> {
    for file in ["op_point_values.raw", "op_point_binary.raw"] {
        let bytes = load(file)?;
        assert_plot_matches(&bytes, "Operating Point", false)?;
        let plot = read_spice_raw(&bytes)?;
        if plot.point_count() != 1 {
            return Err(format!("{file} should hold one point"));
        }
        let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
        let v2 = real(plot.column("v(2)").ok_or("v(2)")?[0])?;
        let i1 = real(plot.column("i(v1)").ok_or("i(v1)")?[0])?;
        if (v1 - 5.0).abs() > 1e-12 {
            return Err(format!("v(1) in {file} is {v1}"));
        }
        if (v2 - 10.0 / 3.0).abs() > 1e-12 {
            return Err(format!("v(2) in {file} is {v2}"));
        }
        if (i1 - 5.0 / 3000.0).abs() > 1e-15 {
            return Err(format!("i(v1) in {file} is {i1}"));
        }
    }
    Ok(())
}

#[test]
fn a_transient_reads_back() -> Result<(), String> {
    let want = [
        (0.0, 0.0, 5e-3),
        (1e-6, 1.65, 3.35e-3),
        (2e-6, 2.72, 2.28e-3),
    ];
    for file in ["tran_values.raw", "tran_binary.raw"] {
        let bytes = load(file)?;
        let plot = read_spice_raw(&bytes)?;
        assert_plot_matches(&bytes, "Transient Analysis", false)?;
        if plot.point_count() != want.len() {
            return Err(format!("{file} has {} points", plot.point_count()));
        }
        let time = plot.column("time").ok_or("time")?;
        let v2 = plot.column("v(2)").ok_or("v(2)")?;
        let iv = plot.column("i(v1)").ok_or("i(v1)")?;
        for (k, (t, v, i)) in want.iter().enumerate() {
            if (real(time[k])? - t).abs() > 1e-15 {
                return Err(format!("{file} time[{k}] mismatch"));
            }
            if (real(v2[k])? - v).abs() > 1e-12 {
                return Err(format!("{file} v(2)[{k}] mismatch"));
            }
            if (real(iv[k])? - i).abs() > 1e-15 {
                return Err(format!("{file} i(v1)[{k}] mismatch"));
            }
        }
    }
    Ok(())
}

#[test]
fn an_ac_sweep_reads_complex_values() -> Result<(), String> {
    let want = [
        (100.0, 1.0, 0.0),
        (
            1000.0,
            std::f64::consts::FRAC_1_SQRT_2,
            -std::f64::consts::FRAC_1_SQRT_2,
        ),
    ];
    for file in ["ac_values.raw", "ac_binary.raw"] {
        let bytes = load(file)?;
        assert_plot_matches(&bytes, "AC Analysis", true)?;
        let plot = read_spice_raw(&bytes)?;
        let freq = plot.column("frequency").ok_or("frequency")?;
        let v2 = plot.column("v(2)").ok_or("v(2)")?;
        for (k, (f, re, im)) in want.iter().enumerate() {
            let (f_re, f_im) = complex(freq[k])?;
            if (f_re - f).abs() > 1e-9 || f_im.abs() > 1e-9 {
                return Err(format!("{file} frequency[{k}] mismatch"));
            }
            let (got_re, got_im) = complex(v2[k])?;
            if (got_re - re).abs() > 1e-12 || (got_im - im).abs() > 1e-12 {
                return Err(format!("{file} v(2)[{k}] mismatch"));
            }
        }
    }
    Ok(())
}

#[test]
fn a_truncated_file_is_refused() -> Result<(), String> {
    let mut bytes = load("tran_values.raw")?;
    bytes.truncate(bytes.len() / 2);
    if read_spice_raw(&bytes).is_ok() {
        return Err("a truncated file was accepted".to_string());
    }
    Ok(())
}

#[test]
fn a_count_that_disagrees_is_refused() -> Result<(), String> {
    let bytes = load("op_point_values.raw")?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "fixture is not utf8")?;
    let bad = text.replace("No. Points: 1", "No. Points: 3");
    if read_spice_raw(bad.as_bytes()).is_ok() {
        return Err("a wrong point count was accepted".to_string());
    }
    Ok(())
}

#[test]
fn a_large_ascii_values_section_reads_back() -> Result<(), String> {
    let n_points = 4100usize;
    let mut text = String::from(
        "Title: generated\nPlotname: Transient Analysis\nFlags: real forward\nNo. Variables: 1\nNo. Points: ",
    );
    text.push_str(&n_points.to_string());
    text.push_str("\nVariables:\n\t0\ttime\ttime\nValues:\n");
    for point in 0..n_points {
        text.push_str(&format!("{point}\t{point}.0\n"));
    }
    let plot = read_spice_raw(text.as_bytes())?;
    if plot.point_count() != n_points {
        return Err(format!(
            "expected {n_points} points but read {}",
            plot.point_count()
        ));
    }
    let time = plot.column("time").ok_or("time")?;
    let last = real(time[n_points - 1])?;
    if (last - (n_points - 1) as f64).abs() > 1e-12 {
        return Err("the last time sample does not match".to_string());
    }
    Ok(())
}

#[test]
fn a_binary_file_with_crlf_line_endings_is_read() -> Result<(), String> {
    let bytes = load("op_point_binary.raw")?;
    let crlf = bytes
        .as_slice()
        .windows(b"\nBinary:\n".len())
        .position(|w| w == b"\nBinary:\n")
        .ok_or("fixture has no Binary marker")?;
    let mut with_crlf = Vec::new();
    with_crlf.extend_from_slice(&bytes[..crlf]);
    with_crlf.extend_from_slice(b"\r\nBinary:\r\n");
    with_crlf.extend_from_slice(&bytes[crlf + b"\nBinary:\n".len()..]);
    assert_plot_matches(&with_crlf, "Operating Point", false)?;
    Ok(())
}

#[test]
fn a_short_ascii_file_that_names_many_points_is_refused_early() -> Result<(), String> {
    let text = "Title: tiny\nPlotname: Transient Analysis\nFlags: real forward\nNo. Variables: 1\nNo. Points: 1000000\nVariables:\n\t0\ttime\ttime\nValues:\n0\t0.0\n";
    let err = match read_spice_raw(text.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("a short file naming many points was accepted".to_string()),
    };
    if !err.contains("room for at most") {
        return Err(format!("unexpected error: {err}"));
    }
    Ok(())
}

#[test]
fn a_file_with_two_plots_behaves_as_documented() -> Result<(), String> {
    let first = load("op_point_values.raw")?;
    let first_text = std::str::from_utf8(&first).map_err(|_| "utf8")?;
    let second = load("tran_values.raw")?;
    let second_text = std::str::from_utf8(&second).map_err(|_| "utf8")?;
    let mut both = String::new();
    both.push_str(first_text.trim_end());
    both.push('\n');
    both.push_str(second_text.trim_start());
    let plot = read_spice_raw(both.as_bytes())?;
    if plot.plot_name != "Operating Point" {
        return Err(format!("wanted first plot, got {:?}", plot.plot_name));
    }
    if plot.point_count() != 1 {
        return Err("first plot should have one point".to_string());
    }
    Ok(())
}

#[test]
fn variables_out_of_order_are_refused() -> Result<(), String> {
    let bytes = load("op_point_values.raw")?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "fixture is not utf8")?;
    let bad = text.replace("\t0\tv(1)", "\t1\tv(1)");
    let err = match read_spice_raw(bad.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("variables out of order were accepted".to_string()),
    };
    if !err.contains("out of order") {
        return Err(format!("unexpected error: {err}"));
    }
    Ok(())
}

#[test]
fn an_oversized_header_is_refused() -> Result<(), String> {
    let mut lines = String::from("Title: big header\n");
    for k in 0..5000 {
        lines.push_str(&format!("Comment{k}: padding\n"));
    }
    let fixture = load("op_point_values.raw")?;
    lines.push_str(std::str::from_utf8(&fixture).map_err(|_| "utf8")?);
    if read_spice_raw(lines.as_bytes()).is_ok() {
        return Err("an oversized header was accepted".to_string());
    }
    Ok(())
}
