//! Reads the compound file container that `.SchLib` and `.PcbLib` files use: a small file
//! system of named storages and streams inside one file.
//!
//! # Rules
//! - Portable: bytes in, bytes out. No file access, no threads.
//! - Every chain walk is bounded by the number of sectors in the file, so a damaged or
//!   hostile file ends in an error, never in a loop.
//! - Names compare without case, as the container format says.
//!
//! # Dependencies
//! - crates/library/src/sexpr.rs (the shared library `Error`)
//!
//! # Do not
//! - Write compound files here; PCBCraft only reads them.
use crate::Error;

/// The first eight bytes of every compound file.
pub const COMPOUND_MAGIC: [u8; 8] = [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];
const HEADER_BYTES: usize = 512;
const DIR_ENTRY_BYTES: usize = 128;
const DIFAT_IN_HEADER: usize = 109;
const MINI_SECTOR_BYTES: usize = 64;
/// Sector numbers from here up are markers (free, end of chain), not sectors.
const FIRST_MARKER: u32 = 0xFFFF_FFFA;
const NO_ENTRY: u32 = 0xFFFF_FFFF;
/// Most storages and streams one file may hold.
const MAX_ENTRIES: usize = 100_000;
const KIND_STORAGE: u8 = 1;
const KIND_STREAM: u8 = 2;
const KIND_ROOT: u8 = 5;

fn bad(text: &str) -> Error {
    Error::Invalid(format!("compound file: {text}"))
}

/// Little-endian `u16` at `at`, when the bytes are there.
pub(crate) fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    let end = at.checked_add(2)?;
    Some(u16::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}
/// Little-endian `u32` at `at`, when the bytes are there.
pub(crate) fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

struct Entry {
    name: String,
    kind: u8,
    left: u32,
    right: u32,
    child: u32,
    start: u32,
    size: usize,
    /// Index of the storage that holds this entry, once the tree has been walked.
    parent: Option<usize>,
}

/// An opened compound file: its directory, and the means to read each stream.
///
/// # Rules
/// - Streams are copied out on request; opening reads only the tables.
///
/// # Dependencies
/// - crates/library/src/sexpr.rs
///
/// # Do not
/// - Keep one per part; open it, read what is needed and drop it.
pub struct CompoundFile<'a> {
    bytes: &'a [u8],
    sector: usize,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    mini: Vec<u8>,
    mini_cutoff: usize,
    entries: Vec<Entry>,
}

impl<'a> CompoundFile<'a> {
    /// Read the tables and the directory of a compound file.
    pub fn open(bytes: &'a [u8]) -> Result<Self, Error> {
        if bytes.get(..COMPOUND_MAGIC.len()) != Some(&COMPOUND_MAGIC[..])
            || bytes.len() < HEADER_BYTES
        {
            return Err(bad("this is not a compound file"));
        }
        let head = |at: usize| u32_at(bytes, at).ok_or_else(|| bad("the header is cut short"));
        let sector = match u16_at(bytes, 30) {
            Some(9) => 512,
            Some(12) => 4096,
            _ => return Err(bad("unknown sector size")),
        };
        let mut file = Self {
            bytes,
            sector,
            fat: Vec::new(),
            mini_fat: Vec::new(),
            mini: Vec::new(),
            mini_cutoff: head(56)? as usize,
            entries: Vec::new(),
        };
        let sectors = bytes.len() / sector;
        let fat_count = head(44)? as usize;
        if fat_count > sectors {
            return Err(bad("the sector table is larger than the file"));
        }
        let mut fat_sectors: Vec<u32> = (0..DIFAT_IN_HEADER)
            .filter_map(|i| u32_at(bytes, 76 + i * 4))
            .take(fat_count)
            .collect();
        let mut next = head(68)?;
        let mut steps = 0;
        while next < FIRST_MARKER && fat_sectors.len() < fat_count {
            steps += 1;
            if steps > sectors {
                return Err(bad("the sector table loops"));
            }
            let block = file.sector_bytes(next)?;
            let per = sector / 4 - 1;
            for i in 0..per {
                if fat_sectors.len() < fat_count
                    && let Some(v) = u32_at(block, i * 4)
                {
                    fat_sectors.push(v);
                }
            }
            next = u32_at(block, per * 4).ok_or_else(|| bad("the sector table is cut short"))?;
        }
        for s in fat_sectors.iter().filter(|s| **s < FIRST_MARKER) {
            let block = file.sector_bytes(*s)?;
            let words: Vec<u32> = (0..sector / 4)
                .filter_map(|i| u32_at(block, i * 4))
                .collect();
            file.fat.extend(words);
        }
        let directory = file.chain(head(48)?)?;
        file.mini_fat = {
            let raw = file.chain(head(60)?)?;
            (0..raw.len() / 4)
                .filter_map(|i| u32_at(&raw, i * 4))
                .collect()
        };
        file.read_directory(&directory)?;
        Ok(file)
    }

    fn sector_bytes(&self, index: u32) -> Result<&'a [u8], Error> {
        let start = (index as usize)
            .checked_add(1)
            .and_then(|n| n.checked_mul(self.sector))
            .ok_or_else(|| bad("a sector number is out of range"))?;
        // The last sector of a file may be cut short.
        let end = start.saturating_add(self.sector).min(self.bytes.len());
        self.bytes
            .get(start..end)
            .filter(|b| !b.is_empty())
            .ok_or_else(|| bad("a sector lies past the end of the file"))
    }

    fn chain(&self, start: u32) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        let mut at = start;
        let mut steps = 0;
        while at < FIRST_MARKER {
            steps += 1;
            if steps > self.fat.len() {
                return Err(bad("a sector chain loops"));
            }
            out.extend_from_slice(self.sector_bytes(at)?);
            at = *self
                .fat
                .get(at as usize)
                .ok_or_else(|| bad("a sector chain leaves the table"))?;
        }
        Ok(out)
    }

    fn mini_chain(&self, start: u32, size: usize) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        let mut at = start;
        let mut steps = 0;
        while at < FIRST_MARKER && out.len() < size {
            steps += 1;
            if steps > self.mini_fat.len() {
                return Err(bad("a small-sector chain loops"));
            }
            let from = at as usize * MINI_SECTOR_BYTES;
            let to = (from + MINI_SECTOR_BYTES).min(self.mini.len());
            out.extend_from_slice(
                self.mini
                    .get(from..to)
                    .ok_or_else(|| bad("a small sector lies past the end"))?,
            );
            at = *self
                .mini_fat
                .get(at as usize)
                .ok_or_else(|| bad("a small-sector chain leaves the table"))?;
        }
        Ok(out)
    }

    fn read_directory(&mut self, raw: &[u8]) -> Result<(), Error> {
        if raw.len() / DIR_ENTRY_BYTES > MAX_ENTRIES {
            return Err(Error::Limit("compound file entry count"));
        }
        for e in raw.as_chunks::<DIR_ENTRY_BYTES>().0 {
            let field = |at: usize| u32_at(e, at).unwrap_or(NO_ENTRY);
            let name_bytes = usize::from(u16_at(e, 64).unwrap_or(0)).clamp(2, 64) - 2;
            let units: Vec<u16> = (0..name_bytes / 2)
                .filter_map(|i| u16_at(e, i * 2))
                .collect();
            self.entries.push(Entry {
                name: String::from_utf16_lossy(&units),
                kind: e.get(66).copied().unwrap_or(0),
                left: field(68),
                right: field(72),
                child: field(76),
                start: field(116),
                size: field(120) as usize,
                parent: None,
            });
        }
        let Some(root) = self.entries.first().filter(|e| e.kind == KIND_ROOT) else {
            return Err(bad("the file has no root folder"));
        };
        let (mini_start, first) = (root.start, root.child);
        self.mini = self.chain(mini_start)?;
        // Each entry is visited once, so a tree that points back at itself still ends.
        let mut seen = vec![false; self.entries.len()];
        let mut open = vec![(first, 0usize)];
        while let Some((index, parent)) = open.pop() {
            let i = index as usize;
            if index == NO_ENTRY || seen.get(i) != Some(&false) {
                continue;
            }
            if let Some(mark) = seen.get_mut(i) {
                *mark = true;
            }
            if let Some(e) = self.entries.get_mut(i) {
                e.parent = Some(parent);
                open.push((e.left, parent));
                open.push((e.right, parent));
                if e.kind == KIND_STORAGE {
                    open.push((e.child, i));
                }
            }
        }
        Ok(())
    }

    fn find(&self, path: &[&str]) -> Option<usize> {
        let mut at = 0;
        for part in path {
            at = self
                .entries
                .iter()
                .position(|e| e.parent == Some(at) && e.name.eq_ignore_ascii_case(part))?;
        }
        Some(at)
    }

    /// Names of the storages at the top of the file, in directory order.
    pub fn storages(&self) -> Vec<&str> {
        self.entries
            .iter()
            .filter(|e| e.parent == Some(0) && e.kind == KIND_STORAGE)
            .map(|e| e.name.as_str())
            .collect()
    }

    /// The bytes of the stream at `path`, or `None` when the file has no such stream.
    pub fn stream(&self, path: &[&str]) -> Result<Option<Vec<u8>>, Error> {
        let Some(entry) = self
            .find(path)
            .and_then(|i| self.entries.get(i))
            .filter(|e| e.kind == KIND_STREAM)
        else {
            return Ok(None);
        };
        if entry.size > self.bytes.len() {
            return Err(bad("a stream is larger than the file"));
        }
        let mut out = if entry.size < self.mini_cutoff {
            self.mini_chain(entry.start, entry.size)?
        } else {
            self.chain(entry.start)?
        };
        if out.len() < entry.size {
            return Err(bad("a stream is cut short"));
        }
        out.truncate(entry.size);
        Ok(Some(out))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY: &[u8] = include_bytes!("../tests/fixtures/binary_library/IC_16PIN.SchLib");

    #[test]
    fn lists_storages_and_reads_their_streams() -> Result<(), String> {
        let file = CompoundFile::open(LIBRARY).map_err(|e| e.to_string())?;
        assert_eq!(file.storages(), vec!["IC_16PIN"]);
        let data = file
            .stream(&["ic_16pin", "data"])
            .map_err(|e| e.to_string())?;
        assert!(data.is_some_and(|d| d.len() > 100));
        assert_eq!(
            file.stream(&["IC_16PIN", "Nothing"])
                .map_err(|e| e.to_string())?,
            None
        );
        Ok(())
    }

    #[test]
    fn damaged_files_end_in_an_error_or_an_answer_never_a_loop() {
        assert!(CompoundFile::open(b"plain text").is_err());
        for cut in (0..LIBRARY.len()).step_by(97) {
            if let Ok(f) = CompoundFile::open(&LIBRARY[..cut]) {
                let _ = f.stream(&["IC_16PIN", "Data"]);
            }
        }
        for at in 0..HEADER_BYTES * 3 {
            let mut copy = LIBRARY.to_vec();
            copy[at] ^= 0xFF;
            if let Ok(f) = CompoundFile::open(&copy) {
                let _ = f.stream(&["IC_16PIN", "Data"]);
            }
        }
    }
}
