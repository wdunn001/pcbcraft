//! A small bounded reader for the ZIP archives part services hand out: stored
//! and deflated entries, read into memory.
//!
//! # Rules
//! - Nothing is written to disk and no entry name is used as a path.
//! - Encrypted entries, other compression methods and the 64-bit form are refused.
//! - Entry count, each unpacked entry and the unpacked total are capped.

/// Largest archive read.
pub const MAX_ARCHIVE_BYTES: usize = 32 * 1024 * 1024;
/// Most entries an archive may list.
const MAX_ENTRIES: usize = 1024;
/// Largest total of the unpacked entries that were asked for.
const MAX_UNPACKED_BYTES: usize = 64 * 1024 * 1024;

/// One unpacked file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipEntry {
    /// Name as written in the archive.
    pub name: String,
    /// Unpacked bytes.
    pub data: Vec<u8>,
}

fn word(bytes: &[u8], at: usize) -> Result<usize, String> {
    bytes
        .get(at..at.saturating_add(2))
        .and_then(|b| <[u8; 2]>::try_from(b).ok())
        .map(|b| usize::from(u16::from_le_bytes(b)))
        .ok_or_else(corrupt)
}

fn long(bytes: &[u8], at: usize) -> Result<usize, String> {
    bytes
        .get(at..at.saturating_add(4))
        .and_then(|b| <[u8; 4]>::try_from(b).ok())
        .and_then(|b| usize::try_from(u32::from_le_bytes(b)).ok())
        .ok_or_else(corrupt)
}

fn corrupt() -> String {
    "the archive is damaged".into()
}

/// Unpack the entries whose name `wanted` accepts, in archive order.
///
/// # Rules
/// - Entries not wanted are never unpacked, so their method does not matter.
pub fn read_zip(bytes: &[u8], wanted: impl Fn(&str) -> bool) -> Result<Vec<ZipEntry>, String> {
    if bytes.len() > MAX_ARCHIVE_BYTES {
        return Err("the archive is over the size limit".into());
    }
    let end = bytes
        .windows(4)
        .rposition(|w| w == b"PK\x05\x06")
        .ok_or_else(|| "the file is not a ZIP archive".to_string())?;
    let count = word(bytes, end + 10)?;
    if count > MAX_ENTRIES {
        return Err("the archive holds too many files".into());
    }
    let mut at = long(bytes, end + 16)?;
    let mut total = 0usize;
    let mut out = Vec::new();
    for _ in 0..count {
        if !bytes
            .get(at..)
            .is_some_and(|b| b.starts_with(b"PK\x01\x02"))
        {
            return Err(corrupt());
        }
        let flags = word(bytes, at + 8)?;
        let method = word(bytes, at + 10)?;
        let packed = long(bytes, at + 20)?;
        let unpacked = long(bytes, at + 24)?;
        let name_len = word(bytes, at + 28)?;
        let skip = word(bytes, at + 30)? + word(bytes, at + 32)?;
        let local = long(bytes, at + 42)?;
        let name = bytes.get(at + 46..at + 46 + name_len).ok_or_else(corrupt)?;
        let name = String::from_utf8_lossy(name).into_owned();
        at = at + 46 + name_len + skip;
        if name.ends_with('/') || !wanted(&name) {
            continue;
        }
        if flags & 1 != 0 {
            return Err("the archive is encrypted".into());
        }
        total = total.saturating_add(unpacked);
        if total > MAX_UNPACKED_BYTES {
            return Err("the unpacked files are over the size limit".into());
        }
        if !bytes
            .get(local..)
            .is_some_and(|b| b.starts_with(b"PK\x03\x04"))
        {
            return Err(corrupt());
        }
        let start = local + 30 + word(bytes, local + 26)? + word(bytes, local + 28)?;
        let body = bytes
            .get(start..start.saturating_add(packed))
            .ok_or_else(corrupt)?;
        let data = match method {
            0 => body.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(body, unpacked)
                .map_err(|_| corrupt())?,
            _ => return Err("the archive uses a compression this app cannot read".into()),
        };
        if data.len() != unpacked {
            return Err(corrupt());
        }
        out.push(ZipEntry { name, data });
    }
    Ok(out)
}
