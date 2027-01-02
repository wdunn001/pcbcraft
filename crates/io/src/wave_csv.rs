//! Waveforms as CSV text, written and read.
//!
//! # Rules
//! - The header is `time (s)` then `name (unit)` per waveform; one row per sample.
//! - A unit ` (` sequence is written as word-joiner plus `(`; names are not encoded.
//! - All waveforms of a file share one time axis; a writer refuses a set that does not.
//! - Numbers have 10 significant digits in exponent form (`1.000000000e-3`) with a dot.
//!   A write then read round trip keeps each sample within 1e-9 relative of the original.
//! - A header cell with a comma, quote or line break is quoted as RFC 4180 states.
//! - The writer ends each line with LF.
//! - Outside quoted fields, the reader treats LF, CRLF and lone CR as a record end.
//!   Line breaks inside a quoted cell stay part of that cell.
//! - A reader names a bad data row by its number, counting the header as row 1.
//!   Duplicate waveform names name row 1 and the column; decreasing time names the row.
//! - The golden file is crates/io/tests/fixtures/sim/two_waves.csv.
//!
//! # Dependencies
//! - crates/sim/src/wave.rs
//!
//! # Do not
//! - Do not read or write a file here; the caller owns the bytes.
use std::collections::HashMap;

use pcbcraft_sim::{MAX_SAMPLES, MAX_WAVES, WaveSet, Waveform};

/// Writes the waveforms as CSV text.
pub fn write_wave_csv(waves: &WaveSet) -> Result<String, String> {
    let list = waves.waves();
    if list.is_empty() {
        return Ok("time (s)\n".to_string());
    }
    let (_, times) = shared_times(list)?;
    let mut out = String::from("time (s)");
    for wave in list {
        out.push(',');
        out.push_str(&csv_header_cell(&wave_header_label(
            wave.name(),
            wave.unit(),
        )));
    }
    out.push('\n');
    for (row, time) in times.iter().enumerate() {
        out.push_str(&format_sample(*time)?);
        for wave in list {
            out.push(',');
            out.push_str(&format_sample(wave.values()[row])?);
        }
        out.push('\n');
    }
    Ok(out)
}

/// Reads CSV text written by [`write_wave_csv`].
///
/// # Rules
/// - Bounded by `MAX_SAMPLES` and `MAX_WAVES`; a ragged row or a bad number is refused.
pub fn read_wave_csv(text: &str) -> Result<WaveSet, String> {
    let mut records = CsvRecordReader::new(text);
    let header_line = records
        .next_record()?
        .ok_or_else(|| "row 1: missing header".to_string())?;
    let header = split_csv_line(&header_line);
    if header.is_empty() || header[0] != "time (s)" {
        return Err("row 1: first column must be time (s)".to_string());
    }
    if header.len() - 1 > MAX_WAVES {
        return Err(format!("row 1: at most {MAX_WAVES} waveforms"));
    }
    let mut names_units = Vec::with_capacity(header.len() - 1);
    let mut first_column_for_name: HashMap<String, usize> = HashMap::new();
    for (wave_idx, cell) in header[1..].iter().enumerate() {
        let col = wave_idx + 2;
        let parsed = parse_wave_header(cell)?;
        if let Some(first_col) = first_column_for_name.insert(parsed.0.clone(), col) {
            return Err(format!(
                "row 1: column {col}: duplicate name {} (also column {first_col})",
                parsed.0
            ));
        }
        names_units.push(parsed);
    }
    let cols = header.len();
    let mut times: Vec<f64> = Vec::new();
    let mut columns: Vec<Vec<f64>> = vec![Vec::new(); names_units.len()];
    let mut data_rows = 0usize;
    while records.has_more_records() {
        let row = data_rows + 2;
        if data_rows >= MAX_SAMPLES {
            return Err(format!("row {row}: at most {MAX_SAMPLES} samples"));
        }
        let line = records
            .next_record()?
            .ok_or_else(|| format!("row {row}: missing data"))?;
        data_rows += 1;
        let fields = split_csv_line(&line);
        if fields.len() != cols {
            return Err(format!(
                "row {row}: expected {cols} columns, got {}",
                fields.len()
            ));
        }
        let t = parse_sample(&fields[0]).map_err(|why| format!("row {row}: {why}"))?;
        times.push(t);
        for (col, field) in fields.iter().skip(1).enumerate() {
            let v = parse_sample(field).map_err(|why| format!("row {row}: {why}"))?;
            columns[col].push(v);
        }
    }
    for i in 1..times.len() {
        if times[i] < times[i - 1] {
            return Err(format!("row {}: time decreases", i + 2));
        }
    }
    let mut set = WaveSet::default();
    for (wave_idx, ((name, unit), values)) in names_units.into_iter().zip(columns).enumerate() {
        let col = wave_idx + 2;
        let wave = Waveform::listed(&name, &unit, times.clone(), values)
            .map_err(|why| listed_error_to_csv_row_column(&why, &name, col))?;
        set.push(wave)
            .map_err(|why| push_error_to_csv_column(&why, col))?;
    }
    Ok(set)
}

fn listed_error_to_csv_row_column(why: &str, name: &str, col: usize) -> String {
    let prefix = format!("waveform {name} goes back in time at index ");
    if let Some(rest) = why.strip_prefix(&prefix) {
        if let Ok(index) = rest.parse::<usize>() {
            return format!("row {}: time decreases", index + 2);
        }
    }
    format!("column {col}: {why}")
}

fn push_error_to_csv_column(why: &str, col: usize) -> String {
    let prefix = "there are two waveforms named ";
    if why.starts_with(prefix) {
        return format!("row 1: column {col}: {why}");
    }
    format!("column {col}: {why}")
}

const UNIT_SPACE_OPEN: &str = "\u{2060}(";

fn wave_header_label(name: &str, unit: &str) -> String {
    let unit = unit.replace(" (", UNIT_SPACE_OPEN);
    format!("{name} ({unit})")
}

fn csv_header_cell(label: &str) -> String {
    if label.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", label.replace('"', "\"\""))
    } else {
        label.to_string()
    }
}

fn parse_wave_header(cell: &str) -> Result<(String, String), String> {
    let Some(open) = cell.rfind(" (") else {
        return Err(format!("column {cell} is not name (unit)"));
    };
    if !cell.ends_with(')') {
        return Err(format!("column {cell} is not name (unit)"));
    }
    let name = cell[..open].to_string();
    let unit = cell[open + 2..cell.len() - 1].replace(UNIT_SPACE_OPEN, " (");
    if name.is_empty() {
        return Err(format!("column {cell} is not name (unit)"));
    }
    Ok((name, unit))
}

fn shared_times(waves: &[Waveform]) -> Result<(usize, Vec<f64>), String> {
    let first = &waves[0];
    let rows = first.values().len();
    let mut times = Vec::with_capacity(rows);
    for i in 0..rows {
        times.push(
            first
                .time(i)
                .ok_or_else(|| "a waveform has no time for each value".to_string())?,
        );
    }
    for wave in &waves[1..] {
        if wave.values().len() != rows {
            return Err("waveforms do not share one time axis".to_string());
        }
        for (i, expected) in times.iter().enumerate() {
            let got = wave
                .time(i)
                .ok_or_else(|| "a waveform has no time for each value".to_string())?;
            if got != *expected {
                return Err("waveforms do not share one time axis".to_string());
            }
        }
    }
    Ok((rows, times))
}

fn format_sample(value: f64) -> Result<String, String> {
    if !value.is_finite() {
        return Err("a sample is not a finite number".to_string());
    }
    if value == 0.0 {
        return Ok("0.000000000e0".to_string());
    }
    let raw = format!("{value:.9e}");
    let Some((mantissa, exp)) = raw.split_once('e') else {
        return Err("could not format a sample".to_string());
    };
    let exp = exp.trim_start_matches('+');
    let mut text = format!("{mantissa}e{exp}");
    if parse_sample(&text).is_err() {
        let Some(adjusted) = nudge_mantissa_toward_zero(mantissa) else {
            return Err("could not format a sample".to_string());
        };
        text = format!("{adjusted}e{exp}");
        if parse_sample(&text).is_err() {
            return Err("could not format a sample".to_string());
        }
    }
    Ok(text)
}

/// Steps the significand one digit toward zero so text near `f64::MAX` stays finite when parsed.
fn nudge_mantissa_toward_zero(mantissa: &str) -> Option<String> {
    let negative = mantissa.starts_with('-');
    let unsigned = mantissa.strip_prefix('-').unwrap_or(mantissa);
    let mut digits: Vec<char> = unsigned.chars().collect();
    for index in (0..digits.len()).rev() {
        let ch = digits[index];
        if ch == '.' || !ch.is_ascii_digit() {
            continue;
        }
        let digit = ch as u8 - b'0';
        if digit > 0 {
            digits[index] = char::from(b'0' + digit - 1);
            break;
        }
        digits[index] = '9';
    }
    let adjusted: String = digits.into_iter().collect();
    Some(if negative {
        format!("-{adjusted}")
    } else {
        adjusted
    })
}

fn parse_sample(text: &str) -> Result<f64, String> {
    text.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("{text} is not a finite number"))
}

/// Walks RFC 4180-style records one at a time without collecting them all first.
struct CsvRecordReader<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
    in_quotes: bool,
    current: String,
    ended: bool,
}

impl<'a> CsvRecordReader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            chars: text.chars().peekable(),
            in_quotes: false,
            current: String::new(),
            ended: false,
        }
    }

    fn has_more_records(&mut self) -> bool {
        if self.ended {
            return false;
        }
        !self.current.is_empty() || self.chars.peek().is_some()
    }

    fn next_record(&mut self) -> Result<Option<String>, String> {
        if self.ended {
            return Ok(None);
        }
        if self.current.is_empty() && self.chars.peek().is_none() {
            self.ended = true;
            return Ok(None);
        }
        loop {
            let Some(ch) = self.chars.next() else {
                if self.in_quotes {
                    return Err("CSV text has an unclosed quote".to_string());
                }
                self.ended = true;
                if self.current.is_empty() {
                    return Ok(None);
                }
                return Ok(Some(std::mem::take(&mut self.current)));
            };
            if self.in_quotes {
                if ch == '"' {
                    if self.chars.peek() == Some(&'"') {
                        self.chars.next();
                        self.current.push('"');
                        self.current.push('"');
                    } else {
                        self.in_quotes = false;
                        self.current.push('"');
                    }
                } else {
                    self.current.push(ch);
                }
            } else if ch == '"' {
                self.in_quotes = true;
                self.current.push(ch);
            } else if ch == '\r' {
                if self.chars.peek() == Some(&'\n') {
                    self.chars.next();
                }
                return Ok(Some(std::mem::take(&mut self.current)));
            } else if ch == '\n' {
                return Ok(Some(std::mem::take(&mut self.current)));
            } else {
                self.current.push(ch);
            }
        }
    }
}

fn split_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(std::mem::take(&mut current));
        } else {
            current.push(ch);
        }
    }
    fields.push(current);
    fields
}

#[cfg(test)]
mod tests {
    use super::CsvRecordReader;

    #[test]
    fn csv_record_reader_quoted_field_with_line_break_is_one_record() -> Result<(), String> {
        let text = "time (s),\"probe\nline (V)\"\n0.000000000e0,1.000000000e0\n";
        let mut reader = CsvRecordReader::new(text);
        let header = reader
            .next_record()?
            .ok_or_else(|| "missing header record".to_string())?;
        if !header.contains("probe\nline (V)") {
            return Err(format!("header was {header}"));
        }
        let row = reader
            .next_record()?
            .ok_or_else(|| "missing data record".to_string())?;
        if row != "0.000000000e0,1.000000000e0" {
            return Err(format!("data row was {row}"));
        }
        if reader.has_more_records() {
            return Err("extra records after one data row".to_string());
        }
        Ok(())
    }

    #[test]
    fn csv_record_reader_refuses_unclosed_quote() -> Result<(), String> {
        let mut reader = CsvRecordReader::new("\"open");
        match reader.next_record() {
            Err(why) if why.contains("unclosed quote") => Ok(()),
            Ok(Some(_)) => Err("unclosed quote produced a record".to_string()),
            Ok(None) => Err("unclosed quote ended the file".to_string()),
            Err(other) => Err(other),
        }
    }
}
