//! What the `.SchLib` and `.PcbLib` readers share: length-prefixed blocks, `|KEY=VALUE|`
//! property text, coordinate units and the kind of a library file.
//!
//! # Rules
//! - Portable: bytes in, definitions out.
//! - One drawing unit is 10 mil (0.254 mm); a raw coordinate is 1/10000 mil.
//! - Property text is Windows-1252; a `%UTF8%KEY` companion wins over `KEY`.
//!
//! # Dependencies
//! - crates/library/src/compound.rs (the container)
//! - crates/library/src/schlib.rs (reads symbols)
//! - crates/library/src/pcblib.rs (reads footprints)
//!
//! # Do not
//! - Guess at a value the file does not state; leave it out and add a note.
use crate::Error;
use crate::compound::{COMPOUND_MAGIC, u32_at};
use crate::sources::SourceError;
use std::collections::BTreeMap;
use std::io::Read;

/// Millimetres in one raw coordinate unit (1/10000 mil).
pub(crate) const RAW_MM: f64 = 2.54e-6;
/// Millimetres in one mil.
pub(crate) const MIL_MM: f64 = 0.0254;
/// Length word bits that hold the size; the top byte holds flags.
const SIZE_MASK: u32 = 0x00FF_FFFF;
/// Most property pairs in one record.
const MAX_FIELDS: usize = 100_000;

pub(crate) fn bad(text: impl Into<String>) -> Error {
    Error::Invalid(text.into())
}

/// True when `bytes` start like a binary library file, whatever the file is called.
pub fn is_binary_library(bytes: &[u8]) -> bool {
    bytes.starts_with(&COMPOUND_MAGIC)
}

/// Walks the bytes of one stream from front to back.
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, at: 0 }
    }
    pub(crate) fn done(&self) -> bool {
        self.at >= self.bytes.len()
    }
    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| bad("a block length is out of range"))?;
        let out = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| bad("the library file is cut short"))?;
        self.at = end;
        Ok(out)
    }
    pub(crate) fn byte(&mut self) -> Result<u8, Error> {
        self.take(1).map(|b| b.first().copied().unwrap_or(0))
    }
    /// A block with a 32-bit length in front: its flag byte and its bytes.
    pub(crate) fn block(&mut self) -> Result<(u8, &'a [u8]), Error> {
        let word = u32_at(self.take(4)?, 0).unwrap_or(0);
        let body = self.take((word & SIZE_MASK) as usize)?;
        Ok(((word >> 24) as u8, body))
    }
    /// A string with an 8-bit length in front.
    pub(crate) fn short_text(&mut self) -> Result<String, Error> {
        let n = usize::from(self.byte()?);
        Ok(decode(self.take(n)?))
    }
}

/// The text of a string block: an 8-bit length, then that many bytes.
pub(crate) fn block_text(body: &[u8]) -> String {
    Cursor::new(body).short_text().unwrap_or_default()
}

/// Windows-1252 text up to the first NUL.
pub(crate) fn decode(bytes: &[u8]) -> String {
    const HIGH: [char; 32] = [
        '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}',
        '\u{8f}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}',
        '\u{2014}', '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}',
        '\u{178}',
    ];
    bytes
        .iter()
        .take_while(|b| **b != 0)
        .map(|b| match b {
            0x80..=0x9F => HIGH
                .get(usize::from(*b - 0x80))
                .copied()
                .unwrap_or(char::REPLACEMENT_CHARACTER),
            b => char::from(*b),
        })
        .collect()
}

/// The `|KEY=VALUE|` pairs of one record. Keys are upper case.
#[derive(Default)]
pub(crate) struct Fields(BTreeMap<String, String>);

impl Fields {
    pub(crate) fn parse(bytes: &[u8]) -> Result<Self, Error> {
        const UTF8: &str = "%UTF8%";
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        let mut map = BTreeMap::new();
        let mut wide = Vec::new();
        for (i, pair) in bytes
            .get(..end)
            .unwrap_or_default()
            .split(|b| *b == b'|')
            .enumerate()
        {
            if i > MAX_FIELDS {
                return Err(Error::Limit("record property count"));
            }
            let Some(eq) = pair.iter().position(|b| *b == b'=') else {
                continue;
            };
            let (key, value) = pair.split_at(eq);
            let value = value.get(1..).unwrap_or_default();
            let key = decode(key).to_ascii_uppercase();
            match key.strip_prefix(UTF8) {
                Some(k) => wide.push((k.to_owned(), String::from_utf8_lossy(value).into_owned())),
                None => {
                    map.entry(key).or_insert_with(|| decode(value));
                }
            }
        }
        map.extend(wide);
        Ok(Self(map))
    }
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.0.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }
    pub(crate) fn text(&self, key: &str) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }
    pub(crate) fn int(&self, key: &str) -> i64 {
        self.text(key).trim().parse().unwrap_or(0)
    }
    pub(crate) fn number(&self, key: &str) -> f64 {
        let v: f64 = self.text(key).trim().parse().unwrap_or(0.0);
        if v.is_finite() { v } else { 0.0 }
    }
    pub(crate) fn flag(&self, key: &str) -> bool {
        matches!(self.text(key), "T" | "TRUE" | "True" | "true")
    }
    /// A length such as `12.5mil`, in millimetres.
    pub(crate) fn mil(&self, key: &str) -> f64 {
        let v: f64 = self
            .text(key)
            .trim()
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .unwrap_or(0.0);
        if v.is_finite() { v * MIL_MM } else { 0.0 }
    }
}

/// Inflate a zlib stream, giving up once it passes `limit` bytes.
pub(crate) fn inflate(bytes: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(bytes)
        .take(limit as u64 + 1)
        .read_to_end(&mut out)
        .map_err(|e| bad(format!("a packed stream could not be read: {e}")))?;
    if out.len() > limit {
        return Err(Error::Limit("packed stream size"));
    }
    Ok(out)
}

/// Rounds away binary noise far below any size a board can have.
pub(crate) fn tidy(v: f64) -> f64 {
    let r = (v * 1e9).round() / 1e9;
    if r == 0.0 { 0.0 } else { r }
}

/// Millimetres from one integer raw coordinate (1/10000 mil) in a binary library file.
pub(crate) fn raw_mm(raw: i32) -> f64 {
    let mm = f64::from(raw) * RAW_MM;
    tidy((mm * 1e6).round() / 1e6)
}

/// One definition read from a binary library file, with what did not come across.
///
/// # Rules
/// - `notes` are plain sentences a person can read. They name what the file holds and
///   PCBCraft left out or simplified.
///
/// # Dependencies
/// - crates/library/src/schlib.rs
///
/// # Do not
/// - Drop `notes`; show them or return them with the import.
#[derive(Clone, Debug, PartialEq)]
pub struct WithNotes<T> {
    /// The symbol or footprint.
    pub definition: T,
    /// What was left out or simplified, in plain words.
    pub notes: Vec<String>,
}

/// Which of the parts in a file is the one called `name`. A file that holds a single part
/// is that part, whatever it calls itself.
pub(crate) fn pick(names: &[&str], name: &str) -> Result<usize, SourceError> {
    match names.iter().position(|n| n.eq_ignore_ascii_case(name)) {
        Some(at) => Ok(at),
        None if names.len() == 1 => Ok(0),
        None => Err(SourceError::NotFound(name.to_owned())),
    }
}

/// Most bytes of a description, so a long list of notes cannot make a part unusable.
const MAX_DESCRIPTION: usize = 900;

/// Add what was left out to a part's description, where a person reading the part sees it.
pub(crate) fn say_left_out(description: &mut String, notes: &[String]) {
    for note in notes {
        if description.len() + note.len() >= MAX_DESCRIPTION {
            return;
        }
        if !description.is_empty() {
            description.push(' ');
        }
        description.push_str(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_text_reads_windows_and_utf8_values() -> Result<(), String> {
        let f =
            Fields::parse(b"|Name=10 k\x80|TEXT=a?|%UTF8%Text=10 k\xCE\xA9|SIZE=12.5mil|\0junk=1")
                .map_err(|e| e.to_string())?;
        assert_eq!(f.text("NAME"), "10 k\u{20ac}");
        assert_eq!(f.text("TEXT"), "10 k\u{3a9}");
        assert!((f.mil("SIZE") - 0.3175).abs() < 1e-12);
        assert_eq!(f.text("JUNK"), "");
        Ok(())
    }

    #[test]
    fn a_packed_stream_may_not_grow_past_its_limit() -> Result<(), String> {
        use std::io::Write;
        let mut e = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        e.write_all(&[0; 5000]).map_err(|e| e.to_string())?;
        let packed = e.finish().map_err(|e| e.to_string())?;
        assert_eq!(
            inflate(&packed, 5000).map_err(|e| e.to_string())?.len(),
            5000
        );
        assert!(inflate(&packed, 4999).is_err());
        Ok(())
    }
}
