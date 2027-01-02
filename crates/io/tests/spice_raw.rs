//! SPICE raw result files: operating point, transient and AC fixtures.

use pcbcraft_io::{MAX_QUOTED_ERROR_LINE_BYTES, SpiceRawSample, read_spice_raw};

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

fn mixed_line_ending_binary_bytes() -> Result<Vec<u8>, String> {
    let bytes = load("op_point_binary.raw")?;
    let marker = b"\nBinary:\n";
    let at = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .ok_or("the binary fixture has no Binary marker")?;
    let mut mixed = bytes[..at].to_vec();
    mixed.extend_from_slice(b"\nBinary:\r\n");
    mixed.extend_from_slice(&bytes[at + marker.len()..]);
    Ok(mixed)
}

#[test]
fn mixed_crlf_binary_marker_starts_payload_after_final_lf() -> Result<(), String> {
    let mixed = mixed_line_ending_binary_bytes()?;
    let needle = b"\nBinary:\r\n";
    let at = mixed
        .windows(needle.len())
        .position(|w| w == needle)
        .ok_or("the mixed file has no Binary marker")?;
    let payload_start = at + needle.len();
    if mixed.len() < payload_start + 8 {
        return Err("the mixed file has no binary payload".to_string());
    }
    // First f64 in the op point fixture is v(1) at 5.0; misaligned payload would not match.
    let plot = read_spice_raw(&mixed)?;
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!(
            "payload at offset {payload_start} gave v(1) = {v1}, expected 5.0"
        ));
    }
    Ok(())
}

#[test]
fn mixed_crlf_binary_marker_reads_expected_f64_values() -> Result<(), String> {
    let mixed = mixed_line_ending_binary_bytes()?;
    assert_plot_matches(&mixed, "Operating Point", false)?;
    let plot = read_spice_raw(&mixed)?;
    if plot.point_count() != 1 {
        return Err("the mixed-ending binary file should hold one point".to_string());
    }
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    let v2 = real(plot.column("v(2)").ok_or("v(2)")?[0])?;
    let i1 = real(plot.column("i(v1)").ok_or("i(v1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!("v(1) in the mixed-ending binary file is {v1}"));
    }
    if (v2 - 10.0 / 3.0).abs() > 1e-12 {
        return Err(format!("v(2) in the mixed-ending binary file is {v2}"));
    }
    if (i1 - 5.0 / 3000.0).abs() > 1e-15 {
        return Err(format!("i(v1) in the mixed-ending binary file is {i1}"));
    }
    Ok(())
}

#[test]
fn a_short_file_with_a_huge_point_count_is_refused() -> Result<(), String> {
    use pcbcraft_io::MAX_POINTS;
    let n_points = MAX_POINTS;
    let text = format!(
        "Title: generated\nPlotname: Transient Analysis\nFlags: real forward\nNo. Variables: 1\nNo. Points: {n_points}\nVariables:\n\t0\ttime\ttime\nValues:\n0\t0.0\n"
    );
    match read_spice_raw(text.as_bytes()) {
        Err(msg) if msg.contains("needs at least") => Ok(()),
        Err(msg) => Err(format!("expected early Values line refusal, got: {msg}")),
        Ok(_) => Err("a huge point count with one Values line was accepted".to_string()),
    }
}

#[test]
fn crlf_binary_whose_payload_contains_lf_binary_marker_yields_expected_values() -> Result<(), String>
{
    let bytes = load("op_point_binary_crlf_payload_lf_marker.raw")?;
    assert_plot_matches(&bytes, "Operating Point", false)?;
    let plot = read_spice_raw(&bytes)?;
    if plot.point_count() != 1 {
        return Err("the fixture should hold one point".to_string());
    }
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    let v2 = real(plot.column("v(2)").ok_or("v(2)")?[0])?;
    let i1 = real(plot.column("i(v1)").ok_or("i(v1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!("v(1) is {v1}"));
    }
    if (v2 - 10.0 / 3.0).abs() > 1e-12 {
        return Err(format!("v(2) is {v2}"));
    }
    if (i1 - 5.0 / 3000.0).abs() > 1e-15 {
        return Err(format!("i(v1) is {i1}"));
    }
    Ok(())
}

#[test]
fn a_crlf_binary_header_reads_back() -> Result<(), String> {
    let bytes = load("op_point_binary.raw")?;
    let marker = b"\nBinary:\n";
    let at = bytes
        .windows(marker.len())
        .position(|w| w == marker)
        .ok_or("the binary fixture has no Binary marker")?;
    let header_end = at + marker.len();
    let header = &bytes[..header_end];
    let payload = &bytes[header_end..];
    let header_crlf: Vec<u8> = header
        .iter()
        .flat_map(|b| {
            if *b == b'\n' {
                b"\r\n"
            } else {
                std::slice::from_ref(b)
            }
        })
        .copied()
        .collect();
    let mut crlf = header_crlf;
    crlf.extend_from_slice(payload);
    assert_plot_matches(&crlf, "Operating Point", false)?;
    let plot = read_spice_raw(&crlf)?;
    if plot.point_count() != 1 {
        return Err("the CRLF binary file should hold one point".to_string());
    }
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!("v(1) in the CRLF binary file is {v1}"));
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
fn a_variable_index_out_of_order_or_repeated_is_refused() -> Result<(), String> {
    let bytes = load("op_point_values.raw")?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "fixture is not utf8")?;
    let out_of_order = text.replace("\t0\tv(1)\tvoltage", "\t1\tv(1)\tvoltage");
    let err = match read_spice_raw(out_of_order.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("an out of order variable index was accepted".to_string()),
    };
    if err != "variable index 0 expected but read 1" {
        return Err(format!(
            "expected the out of order variable index message, got: {err}"
        ));
    }
    let repeated = text.replace("\t1\tv(2)\tvoltage", "\t0\tv(2)\tvoltage");
    let err = match read_spice_raw(repeated.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("a repeated variable index was accepted".to_string()),
    };
    if err != "variable index 1 expected but read 0" {
        return Err(format!(
            "expected the repeated variable index message, got: {err}"
        ));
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

fn append_second_plot_ascii(base: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    out.extend_from_slice(
        b"Title: second plot\nPlotname: Second\nFlags: real\nNo. Variables: 1\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\nValues:\n0\t0.0\n",
    );
    out
}

fn append_second_plot_binary(base: &[u8]) -> Vec<u8> {
    let mut out = base.to_vec();
    out.extend_from_slice(
        b"Title: second plot\nPlotname: Second\nFlags: real\nNo. Variables: 1\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\nBinary:\n",
    );
    out.extend_from_slice(&0.0f64.to_le_bytes());
    out
}

fn ascii_fixture_with_indented_line_after_last_point(extra_line: &str) -> Result<Vec<u8>, String> {
    let mut text = std::str::from_utf8(&load("op_point_values.raw")?)
        .map_err(|_| "fixture is not utf8")?
        .to_string();
    text.push('\n');
    text.push_str(extra_line);
    Ok(text.into_bytes())
}

#[test]
fn an_indented_title_after_the_last_ascii_point_is_refused() -> Result<(), String> {
    let bytes = ascii_fixture_with_indented_line_after_last_point(" Title: trailing")?;
    if read_spice_raw(&bytes).is_ok() {
        return Err("an indented Title line after the last point was accepted".to_string());
    }
    Ok(())
}

#[test]
fn an_indented_plotname_after_the_last_ascii_point_is_refused() -> Result<(), String> {
    let bytes = ascii_fixture_with_indented_line_after_last_point(" Plotname: trailing")?;
    if read_spice_raw(&bytes).is_ok() {
        return Err("an indented Plotname line after the last point was accepted".to_string());
    }
    Ok(())
}

#[test]
fn an_indented_date_after_the_last_ascii_point_is_refused() -> Result<(), String> {
    let bytes =
        ascii_fixture_with_indented_line_after_last_point(" Date: Mon Jan 1 00:00:00 2026")?;
    if read_spice_raw(&bytes).is_ok() {
        return Err("an indented Date line after the last point was accepted".to_string());
    }
    Ok(())
}

#[test]
fn a_second_ascii_plot_is_ignored() -> Result<(), String> {
    let bytes = append_second_plot_ascii(&load("op_point_values.raw")?);
    let plot = read_spice_raw(&bytes)?;
    assert_plot_matches(&bytes, "Operating Point", false)?;
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!("v(1) is {v1} after a second plot suffix"));
    }
    Ok(())
}

#[test]
fn extra_binary_bytes_without_a_plot_header_are_refused() -> Result<(), String> {
    let mut bytes = load("op_point_binary.raw")?;
    bytes.extend_from_slice(b"\x00\x00junk");
    if read_spice_raw(&bytes).is_ok() {
        return Err("extra binary bytes without a plot header were accepted".to_string());
    }
    Ok(())
}

#[test]
fn a_second_binary_plot_is_ignored() -> Result<(), String> {
    let bytes = append_second_plot_binary(&load("op_point_binary.raw")?);
    let plot = read_spice_raw(&bytes)?;
    assert_plot_matches(&bytes, "Operating Point", false)?;
    if plot.point_count() != 1 {
        return Err("the first binary plot should still have one point".to_string());
    }
    let v1 = real(plot.column("v(1)").ok_or("v(1)")?[0])?;
    if (v1 - 5.0).abs() > 1e-12 {
        return Err(format!("v(1) is {v1} after a second plot suffix"));
    }
    Ok(())
}

#[test]
fn non_integer_variable_index_error_includes_the_offending_line() -> Result<(), String> {
    let bad_line = "\tbad\tv(1)\tvoltage";
    let text = format!(
        "\
Title: generated\n\
Plotname: Transient Analysis\n\
Flags: real forward\n\
No. Variables: 2\n\
No. Points: 1\n\
Variables:\n\
\t0\ttime\ttime\n\
{bad_line}\n\
Values:\n\
0\t0.0\n\
\t1.0\n"
    );
    let err = match read_spice_raw(text.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("expected parse to fail for a non-integer variable index".into()),
    };
    if !err.contains(bad_line) {
        return Err(format!(
            "expected the bad variable line in the error, got: {err}"
        ));
    }
    if !err.contains("a variable index is not an integer") {
        return Err(format!(
            "expected the index message in the error, got: {err}"
        ));
    }
    Ok(())
}

#[test]
fn variable_line_with_no_name_error_includes_the_offending_line() -> Result<(), String> {
    let bad_line = "\t0";
    let text = format!(
        "\
Title: generated\n\
Plotname: Transient Analysis\n\
Flags: real forward\n\
No. Variables: 1\n\
No. Points: 1\n\
Variables:\n\
{bad_line}\n\
Values:\n\
0\t0.0\n"
    );
    let err = match read_spice_raw(text.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("expected parse to fail for a variable line with no name".into()),
    };
    if !err.contains(bad_line) {
        return Err(format!(
            "expected the bad variable line in the error, got: {err}"
        ));
    }
    if !err.contains("a variable line has no name") {
        return Err(format!(
            "expected the no-name message in the error, got: {err}"
        ));
    }
    Ok(())
}

#[test]
fn a_binary_marker_inside_variables_names_the_bad_line() -> Result<(), String> {
    let text = "\
Title: generated\n\
Plotname: Transient Analysis\n\
Flags: real forward\n\
No. Variables: 2\n\
No. Points: 1\n\
Variables:\n\
\t0\ttime\ttime\n\
Binary: misplaced\n\
Values:\n\
0\t0.0\n\
\t1.0\n";
    let err = match read_spice_raw(text.as_bytes()) {
        Err(e) => e,
        Ok(_) => return Err("expected parse to fail for a Binary marker in Variables".into()),
    };
    if !err.contains("Binary: misplaced") {
        return Err(format!(
            "expected the bad variable line in the error, got: {err}"
        ));
    }
    Ok(())
}

#[test]
fn very_long_variables_line_keeps_error_message_short() -> Result<(), String> {
    let pad = "p".repeat(50_000);
    let text = format!(
        "\
Title: generated\n\
Plotname: Transient Analysis\n\
Flags: real forward\n\
No. Variables: 2\n\
No. Points: 1\n\
Variables:\n\
\t0\ttime\ttime\n\
Binary: {pad}\n\
Values:\n\
0\t0.0\n\
\t1.0\n"
    );
    let err = match read_spice_raw(text.as_bytes()) {
        Err(e) => e,
        Ok(_) => {
            return Err("expected parse to fail for a Binary marker in Variables".into());
        }
    };
    let prefix = "the variable line is not valid: ";
    let quoted = err
        .strip_prefix(prefix)
        .ok_or_else(|| format!("expected a variable line error, got: {err}"))?;
    if quoted.len() > MAX_QUOTED_ERROR_LINE_BYTES {
        return Err(format!(
            "quoted line is {} bytes, above the {MAX_QUOTED_ERROR_LINE_BYTES} byte cap",
            quoted.len()
        ));
    }
    if !quoted.contains("(shortened)") {
        return Err(format!(
            "expected a shortened marker in the quoted line, got: {quoted}"
        ));
    }
    if err.len() > prefix.len() + MAX_QUOTED_ERROR_LINE_BYTES {
        return Err(format!(
            "full error is {} bytes, expected at most {}",
            err.len(),
            prefix.len() + MAX_QUOTED_ERROR_LINE_BYTES
        ));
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
