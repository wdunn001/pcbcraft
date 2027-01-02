//! SPICE simulator raw result files: read plot metadata and trace columns from bytes.
//!
//! # Rules
//! - The header follows the published rawfile layout: `Plotname`, `Flags`, counts,
//!   `Variables`, then `Values:` (ASCII) or `Binary:` (little endian `f64` payload).
//! - One call reads the first plot only; further plots in the file are ignored.
//!   Complex plots store `re,im` in ASCII and pairs of doubles in binary.
//! - `MAX_RAW_BYTES`, `MAX_HEADER_LINES`, `MAX_VARIABLES` and `MAX_POINTS` bound input.
//! - `MAX_QUOTED_ERROR_LINE_BYTES` caps bad variable lines copied into parse errors.
//! - ASCII `Values:` columns reserve capacity only after the section has enough lines.
//!
//! # Dependencies
//! - crates/sim/src/wave.rs (`MAX_SAMPLES`)
//!
//! # Do not
//! - Do not read the filesystem here; the caller passes bytes.
use std::str::FromStr;

/// Largest raw file this reader accepts.
pub const MAX_RAW_BYTES: usize = 64 * 1024 * 1024;
/// Most header lines before the data section.
pub const MAX_HEADER_LINES: usize = 4096;
/// Most variables per plot.
pub const MAX_VARIABLES: usize = 4096;
/// Most points per variable column.
pub const MAX_POINTS: usize = pcbcraft_sim::MAX_SAMPLES;
/// Longest offending header line copied into a parse error message.
pub const MAX_QUOTED_ERROR_LINE_BYTES: usize = 120;
const QUOTED_LINE_SHORTENED_SUFFIX: &str = " (shortened)";

/// One variable row from the `Variables:` table.
#[derive(Clone, Debug, PartialEq)]
pub struct SpiceRawVariable {
    /// Index in the rawfile table.
    pub index: u32,
    /// Trace name, for example `v(out)`.
    pub name: String,
    /// Type word from the file, for example `voltage` or `time`.
    pub kind: String,
}

/// One sample in a trace column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpiceRawSample {
    /// A real-valued sample.
    Real(f64),
    /// A complex sample in rectangular form.
    Complex {
        /// Real component of the sample.
        re: f64,
        /// Imaginary component of the sample.
        im: f64,
    },
}

/// One plot: name, complexity, variables, and column data.
#[derive(Clone, Debug, PartialEq)]
pub struct SpiceRawPlot {
    /// The `Plotname:` field.
    pub plot_name: String,
    /// True when the `Flags:` line names `complex`.
    pub complex: bool,
    /// Variable definitions in index order.
    pub variables: Vec<SpiceRawVariable>,
    /// One column per variable; each column has `point_count()` rows.
    pub columns: Vec<Vec<SpiceRawSample>>,
}

impl SpiceRawPlot {
    /// Returns the number of points in every column.
    pub fn point_count(&self) -> usize {
        self.columns.first().map_or(0, Vec::len)
    }

    /// Returns the column for `name`, when the plot defines it.
    pub fn column(&self, name: &str) -> Option<&[SpiceRawSample]> {
        let index = self.variables.iter().position(|v| v.name == name)?;
        self.columns.get(index).map(Vec::as_slice)
    }
}

/// Reads the first plot from SPICE raw result bytes.
///
/// # Rules
/// - Refuses empty input, non text headers, counts above limits, and short data.
/// - Ignores bytes after the first plot when the file holds more than one plot.
pub fn read_spice_raw(bytes: &[u8]) -> Result<SpiceRawPlot, String> {
    if bytes.is_empty() {
        return Err("the raw file is empty".to_string());
    }
    if bytes.len() > MAX_RAW_BYTES {
        return Err(format!(
            "the raw file is {len} bytes, above the {MAX_RAW_BYTES} byte limit",
            len = bytes.len()
        ));
    }
    let (header_text, payload) = split_header(bytes)?;
    parse_plot(header_text, payload)
}

fn split_header(bytes: &[u8]) -> Result<(String, &[u8]), String> {
    const BINARY_MARKERS: &[&[u8]] = &[b"\nBinary:\n", b"\nBinary:\r\n", b"\r\nBinary:\r\n"];
    let Some((at, needle)) = BINARY_MARKERS
        .iter()
        .filter_map(|needle| find_subslice(bytes, needle).map(|at| (at, *needle)))
        .min_by_key(|(at, _)| *at)
    else {
        let text = std::str::from_utf8(bytes)
            .map_err(|_| "the raw file is not valid UTF-8 text".to_string())?;
        return Ok((text.to_string(), &[]));
    };
    let header = std::str::from_utf8(&bytes[..at])
        .map_err(|_| "the raw header before Binary is not valid UTF-8".to_string())?
        .to_string();
    let start = at + needle.len();
    if start > bytes.len() {
        return Err("the raw file ends inside the Binary marker".to_string());
    }
    Ok((header, &bytes[start..]))
}

fn find_subslice(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// Line prefixes that mark the start of the next plot when scanning file tail.
const NEXT_PLOT_HEADER_PREFIXES: &[&str] = &["Title:", "Plotname:", "Date:"];

/// True when `line` begins a next-plot header at column zero.
fn line_starts_next_plot_header(line: &str) -> bool {
    NEXT_PLOT_HEADER_PREFIXES
        .iter()
        .any(|prefix| line.starts_with(prefix))
}

/// True when leading whitespace precedes a next-plot header on the same line.
fn line_is_indented_next_plot_header(line: &str) -> bool {
    let trimmed = line.trim_start();
    trimmed.len() < line.len()
        && NEXT_PLOT_HEADER_PREFIXES
            .iter()
            .any(|prefix| trimmed.starts_with(prefix))
}

fn binary_tail_is_next_plot_header(tail: &[u8]) -> bool {
    let tail = tail.trim_ascii_start();
    NEXT_PLOT_HEADER_PREFIXES
        .iter()
        .any(|prefix| tail.starts_with(prefix.as_bytes()))
}

fn parse_plot(header_text: String, binary: &[u8]) -> Result<SpiceRawPlot, String> {
    let mut plot_name = String::new();
    let mut complex = false;
    let mut var_count: Option<usize> = None;
    let mut point_count: Option<usize> = None;
    let mut variables: Vec<SpiceRawVariable> = Vec::new();
    let mut mode = HeaderMode::Preamble;
    let mut header_lines = 0usize;
    let mut values_block: Option<String> = None;

    for line in header_text.split('\n') {
        let line = line.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if matches!(mode, HeaderMode::Preamble | HeaderMode::Variables) {
            header_lines = header_lines.saturating_add(1);
            if header_lines > MAX_HEADER_LINES {
                return Err(format!(
                    "the raw header has more than {MAX_HEADER_LINES} lines"
                ));
            }
        }
        if let Some(rest) = line.strip_prefix("Values:") {
            if matches!(mode, HeaderMode::ValuesTail) {
                break;
            }
            let mut block = String::new();
            if !rest.is_empty() {
                block.push_str(rest.trim_start());
            }
            values_block = Some(block);
            mode = HeaderMode::ValuesTail;
            continue;
        }
        match mode {
            HeaderMode::Preamble => {
                if let Some(rest) = line.strip_prefix("Plotname:") {
                    plot_name = rest.trim().to_string();
                } else if let Some(rest) = line.strip_prefix("Flags:") {
                    complex = rest
                        .split_whitespace()
                        .any(|w| w.eq_ignore_ascii_case("complex"));
                } else if let Some(rest) = line.strip_prefix("No. Variables:") {
                    var_count = Some(parse_usize(rest, "No. Variables")?);
                } else if let Some(rest) = line.strip_prefix("No. Points:") {
                    point_count = Some(parse_usize(rest, "No. Points")?);
                } else if line == "Variables:" {
                    mode = HeaderMode::Variables;
                }
            }
            HeaderMode::Variables => {
                if line.starts_with("Binary:") {
                    let quoted = quoted_offending_line(line);
                    return Err(format!("the variable line is not valid: {quoted}"));
                }
                let expected = u32::try_from(variables.len())
                    .map_err(|_| "the raw file lists too many variables".to_string())?;
                variables.push(parse_variable_line(line, expected)?);
            }
            HeaderMode::ValuesTail => {
                if line_is_indented_next_plot_header(line) {
                    return Err(format!(
                        "the Values section has an indented plot header line: {}",
                        quoted_offending_line(line)
                    ));
                }
                if line_starts_next_plot_header(line) {
                    break;
                }
                let block = values_block.get_or_insert_with(String::new);
                if !block.is_empty() {
                    block.push('\n');
                }
                block.push_str(line);
            }
        }
    }

    let n_vars = var_count.ok_or("the raw file names no variable count".to_string())?;
    let n_points = point_count.ok_or("the raw file names no point count".to_string())?;
    check_counts(n_vars, n_points)?;
    if variables.len() != n_vars {
        return Err(format!(
            "the raw file names {n_vars} variables but lists {}",
            variables.len()
        ));
    }
    if plot_name.is_empty() {
        return Err("the raw file has no plot name".to_string());
    }

    let value_size = if complex { 16 } else { 8 };
    let need_bytes = n_points
        .checked_mul(n_vars)
        .and_then(|p| p.checked_mul(value_size))
        .ok_or("the raw point and variable counts overflow".to_string())?;

    let columns = if let Some(text) = values_block {
        if !binary.is_empty() {
            return Err("the raw file has both Values text and a Binary payload".to_string());
        }
        read_ascii_values(&text, n_vars, n_points, complex)?
    } else if !binary.is_empty() {
        if binary.len() < need_bytes {
            return Err(format!(
                "the raw binary payload is {} bytes but needs {need_bytes}",
                binary.len()
            ));
        }
        if binary.len() > need_bytes && !binary_tail_is_next_plot_header(&binary[need_bytes..]) {
            return Err(format!(
                "the raw binary payload is {} bytes but needs {need_bytes}",
                binary.len()
            ));
        }
        read_binary_columns(&binary[..need_bytes], n_vars, n_points, complex)?
    } else {
        return Err("the raw file has no Values or Binary data".to_string());
    };

    Ok(SpiceRawPlot {
        plot_name,
        complex,
        variables,
        columns,
    })
}

enum HeaderMode {
    Preamble,
    Variables,
    ValuesTail,
}

/// Returns a copy of `line` for error text, capped at [`MAX_QUOTED_ERROR_LINE_BYTES`].
fn quoted_offending_line(line: &str) -> String {
    if line.len() <= MAX_QUOTED_ERROR_LINE_BYTES {
        return line.to_owned();
    }
    let budget = MAX_QUOTED_ERROR_LINE_BYTES - QUOTED_LINE_SHORTENED_SUFFIX.len();
    let mut cut = budget;
    while cut > 0 && !line.is_char_boundary(cut) {
        cut -= 1;
    }
    if cut == 0 {
        return QUOTED_LINE_SHORTENED_SUFFIX.trim().to_owned();
    }
    format!("{}{}", &line[..cut], QUOTED_LINE_SHORTENED_SUFFIX)
}

fn parse_usize(text: &str, field: &str) -> Result<usize, String> {
    let n = text
        .trim()
        .parse::<usize>()
        .map_err(|_| format!("{field} is not an integer"))?;
    Ok(n)
}

fn check_counts(n_vars: usize, n_points: usize) -> Result<(), String> {
    if n_vars == 0 {
        return Err("the raw file names zero variables".to_string());
    }
    if n_points == 0 {
        return Err("the raw file names zero points".to_string());
    }
    if n_vars > MAX_VARIABLES {
        return Err(format!(
            "the raw file names {n_vars} variables, above the {MAX_VARIABLES} limit"
        ));
    }
    if n_points > MAX_POINTS {
        return Err(format!(
            "the raw file names {n_points} points, above the {MAX_POINTS} limit"
        ));
    }
    Ok(())
}

fn parse_variable_line(line: &str, expected_index: u32) -> Result<SpiceRawVariable, String> {
    let trimmed = line.trim();
    let mut parts = trimmed.split_whitespace();
    let index = parts
        .next()
        .ok_or("a variable line is empty".to_string())?
        .parse::<u32>()
        .map_err(|_| format!("a variable index is not an integer: {line}"))?;
    if index != expected_index {
        return Err(format!(
            "variable index {expected_index} expected but read {index}"
        ));
    }
    let name = parts
        .next()
        .ok_or_else(|| format!("a variable line has no name: {line}"))?
        .to_string();
    let kind = parts.next().unwrap_or("").to_string();
    Ok(SpiceRawVariable { index, name, kind })
}

fn read_ascii_values(
    text: &str,
    n_vars: usize,
    n_points: usize,
    complex: bool,
) -> Result<Vec<Vec<SpiceRawSample>>, String> {
    let need_lines = n_points
        .checked_mul(n_vars)
        .ok_or("the Values point and variable counts overflow".to_string())?;
    let have_lines = text.lines().filter(|line| !line.trim().is_empty()).count();
    if have_lines < need_lines {
        return Err(format!(
            "the Values section has {have_lines} lines but needs at least {need_lines} for {n_points} points and {n_vars} variables"
        ));
    }
    let mut columns = vec![Vec::with_capacity(n_points); n_vars];
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    for point in 0..n_points {
        let first = lines
            .next()
            .ok_or("the Values section ends before every point is read".to_string())?;
        let mut tokens = TokenLine::new(first);
        let index = tokens.next_usize("point index")?;
        if index != point {
            return Err(format!(
                "Values point {point} expected index {point} but read {index}"
            ));
        }
        columns[0].push(parse_sample_token(
            tokens.next_token("first value")?,
            complex,
        )?);
        for (col, column) in columns.iter_mut().enumerate().take(n_vars).skip(1) {
            let follow = lines
                .next()
                .ok_or(format!("Values point {point} is missing variable {col}"))?;
            let mut follow_tokens = TokenLine::new(follow);
            column.push(parse_sample_token(
                follow_tokens.next_token("value")?,
                complex,
            )?);
        }
    }
    if lines.next().is_some() {
        return Err("the Values section has more points than the header names".to_string());
    }
    Ok(columns)
}

struct TokenLine<'a> {
    rest: &'a str,
}

impl<'a> TokenLine<'a> {
    fn new(line: &'a str) -> Self {
        Self {
            rest: line.trim_start(),
        }
    }

    fn next_token(&mut self, field: &str) -> Result<&'a str, String> {
        if self.rest.is_empty() {
            return Err(format!("Values line has no {field}"));
        }
        if self.rest.starts_with('\t') || self.rest.starts_with(' ') {
            self.rest = self.rest.trim_start();
        }
        let (token, tail) = match self.rest.find(|c: char| c.is_whitespace()) {
            Some(i) => (&self.rest[..i], self.rest[i..].trim_start()),
            None => (self.rest, ""),
        };
        if token.is_empty() {
            return Err(format!("Values line has no {field}"));
        }
        self.rest = tail;
        Ok(token)
    }

    fn next_usize(&mut self, field: &str) -> Result<usize, String> {
        let token = self.next_token(field)?;
        token
            .parse::<usize>()
            .map_err(|_| format!("{field} is not an integer"))
    }
}

fn parse_sample_token(token: &str, complex: bool) -> Result<SpiceRawSample, String> {
    if complex {
        let (re, im) = token
            .split_once(',')
            .ok_or("a complex value needs re,im".to_string())?;
        let re = parse_f64(re)?;
        let im = parse_f64(im)?;
        Ok(SpiceRawSample::Complex { re, im })
    } else {
        Ok(SpiceRawSample::Real(parse_f64(token)?))
    }
}

fn parse_f64(text: &str) -> Result<f64, String> {
    let v = f64::from_str(text.trim()).map_err(|_| format!("{text} is not a finite number"))?;
    if !v.is_finite() {
        return Err(format!("{text} is not a finite number"));
    }
    Ok(v)
}

fn read_binary_columns(
    bytes: &[u8],
    n_vars: usize,
    n_points: usize,
    complex: bool,
) -> Result<Vec<Vec<SpiceRawSample>>, String> {
    let mut columns = vec![Vec::with_capacity(n_points); n_vars];
    let mut offset = 0usize;
    for _point in 0..n_points {
        for column in columns.iter_mut().take(n_vars) {
            if complex {
                let re = read_f64_le(bytes, &mut offset)?;
                let im = read_f64_le(bytes, &mut offset)?;
                column.push(SpiceRawSample::Complex { re, im });
            } else {
                column.push(SpiceRawSample::Real(read_f64_le(bytes, &mut offset)?));
            }
        }
    }
    if offset != bytes.len() {
        return Err("the raw binary payload has trailing bytes".to_string());
    }
    Ok(columns)
}

fn read_f64_le(bytes: &[u8], offset: &mut usize) -> Result<f64, String> {
    if *offset + 8 > bytes.len() {
        return Err("the raw binary payload ends before every value is read".to_string());
    }
    let chunk: [u8; 8] = bytes[*offset..*offset + 8]
        .try_into()
        .map_err(|_| "binary value read failed".to_string())?;
    *offset += 8;
    let v = f64::from_le_bytes(chunk);
    if !v.is_finite() {
        return Err("a binary value is not finite".to_string());
    }
    Ok(v)
}

#[cfg(test)]
mod plot_header_prefix_tests {
    use super::*;

    fn count_literal(hay: &str, needle: &str) -> usize {
        hay.match_indices(needle).count()
    }

    /// Guards issue #2757: next-plot detection must not reintroduce duplicated prefix literals.
    #[test]
    fn production_source_lists_each_next_plot_header_prefix_once() -> Result<(), String> {
        let source = include_str!("spice_raw.rs");
        let production = source.split("\n#[cfg(test)]").next().unwrap_or(source);
        let checks = [
            ("Title:", 1usize),
            ("Date:", 1),
            // Doc comment, shared list, and preamble `Plotname:` field parser.
            ("Plotname:", 3),
        ];
        for (needle, want) in checks {
            let got = count_literal(production, needle);
            if got != want {
                return Err(format!(
                    "expected {needle} to appear {want} time(s) in production source, found {got}"
                ));
            }
        }
        Ok(())
    }

    #[test]
    fn existing_spice_raw_tests_still_pass() -> Result<(), String> {
        let ascii = b"Title: t\nPlotname: First\nFlags: real\nNo. Variables: 1\nNo. Points: 1\nVariables:\n\t0\ttime\ttime\nValues:\n0\t0.0\nTitle: second\nPlotname: Second\n";
        let plot = read_spice_raw(ascii)?;
        if plot.plot_name != "First" {
            return Err(format!(
                "expected plot name First but read {}",
                plot.plot_name
            ));
        }
        if plot.point_count() != 1 {
            return Err("the first plot should still have one point".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod split_header_tests {
    use super::split_header;

    #[test]
    fn splits_at_the_earliest_supported_binary_marker() -> Result<(), String> {
        let payload = b"\x00\x00\x00\x00\x00\x00\xf0?\nBinary:\n\xff";
        let mut file = b"Plotname: t\nVariables:\n\t0\tx\ttime\r\nBinary:\r\n".to_vec();
        file.extend_from_slice(payload);
        let (_header, tail) = split_header(&file)?;
        if tail.len() != payload.len() {
            return Err(format!(
                "split at {} payload bytes, wanted {}",
                tail.len(),
                payload.len()
            ));
        }
        if tail != payload {
            return Err("the binary payload does not start at the CRLF marker".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod quoted_line_tests {
    use super::*;

    #[test]
    fn quoted_binary_line_in_variables_error_is_capped() {
        let line = format!("Binary: {}", "x".repeat(10_000));
        let quoted = quoted_offending_line(&line);
        assert!(
            quoted.len() <= MAX_QUOTED_ERROR_LINE_BYTES,
            "quoted len {} above cap",
            quoted.len()
        );
    }

    #[test]
    fn capped_quoted_line_shows_shortened_marker() {
        let line = format!("Binary: {}", "z".repeat(500));
        let quoted = quoted_offending_line(&line);
        assert!(quoted.contains("(shortened)"));
        assert!(quoted.len() <= MAX_QUOTED_ERROR_LINE_BYTES);
    }

    #[test]
    fn quoted_line_truncation_does_not_split_utf8() {
        let line = format!("Binary: {}{}", "a".repeat(100), "\u{03a9}".repeat(40));
        let quoted = quoted_offending_line(&line);
        assert!(std::str::from_utf8(quoted.as_bytes()).is_ok());
        assert!(quoted.len() <= MAX_QUOTED_ERROR_LINE_BYTES);
        if line.len() > MAX_QUOTED_ERROR_LINE_BYTES {
            assert!(quoted.ends_with(QUOTED_LINE_SHORTENED_SUFFIX));
        }
    }

    #[test]
    fn a_short_offending_line_is_quoted_unchanged() {
        let line = "Binary: misplaced";
        let quoted = quoted_offending_line(line);
        assert_eq!(quoted, line);
    }
}
