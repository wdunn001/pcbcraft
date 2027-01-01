//! Files the user adds to a message: pictures, text and PDFs, and any other file by its place.
//!
//! Adapted from SolidCraft (MIT OR Apache-2.0), commit 32558d0a:
//! `crates/ui-egui/src/agent_chat/attach.rs`.
//!
//! Rules: each file is checked and bounded before it is kept, and a refused one says why. The
//! model is told what arrived. Only a coding agent on this computer is pointed to a file by its
//! place; a model behind an address cannot read it.
//! Dependencies: `backend.rs` (`PromptPart`), `image` scales down PNG and BMP pictures.

use crate::{PromptPart, base64};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Most files on one message.
pub const MAX_FILES: usize = 8;
/// Largest text file sent in full.
const MAX_TEXT_BYTES: usize = 256 * 1024;
/// Largest PDF sent as a document; a bigger one goes by its place.
const MAX_PDF_BYTES: usize = 12 * 1024 * 1024;
/// Largest file read at all.
pub const MAX_READ_BYTES: u64 = 40 * 1024 * 1024;
/// A picture's longer side is scaled down to this.
const MAX_SIDE: u32 = 2048;
/// Largest picture sent; written as base64 it stays under 5 MB.
const MAX_SENT_BYTES: usize = 3_750_000;
/// Largest picture decoded, on a side, so a false header cannot ask for gigabytes.
const MAX_DECODE_SIDE: u32 = 20_000;

#[derive(Clone, Debug, PartialEq)]
enum Content {
    Picture {
        mime: &'static str,
        bytes: Arc<Vec<u8>>,
    },
    Text(Arc<str>),
    Pdf(Arc<Vec<u8>>),
    /// Not sent: the agent reads it from its place.
    Elsewhere,
}

/// One file on a message.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    /// The file name shown on the message.
    pub name: String,
    /// Where it is on this computer, when that is known.
    path: Option<PathBuf>,
    content: Content,
}

/// What the receiver of a message can take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Takes {
    /// It can look at pictures.
    pub pictures: bool,
    /// It can read PDFs.
    pub documents: bool,
    /// It runs on this computer and can open files itself.
    pub paths: bool,
}

/// The kind of picture, from its first bytes.
fn picture_kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        [b'B', b'M', ..] => Some("image/bmp"),
        _ => None,
    }
}

/// A PNG or BMP as a PNG that is small enough to send.
fn scaled(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODE_SIDE);
    limits.max_image_height = Some(MAX_DECODE_SIDE);
    limits.max_alloc = Some(1024 * 1024 * 1024);
    reader.limits(limits);
    let mut picture = reader.decode().map_err(|e| e.to_string())?;
    let mut side = MAX_SIDE;
    loop {
        if picture.width().max(picture.height()) > side {
            picture = picture.resize(side, side, image::imageops::FilterType::Triangle);
        }
        let mut png = Vec::new();
        picture
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        if png.len() <= MAX_SENT_BYTES {
            return Ok(png);
        }
        side = picture.width().max(picture.height()) / 2;
        if side < 64 {
            return Err("it is too large to send".into());
        }
    }
}

/// The pixels on the longer side of a PNG, from its header.
fn png_side(bytes: &[u8]) -> Option<u32> {
    let number = |at: usize| {
        let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
        Some(u32::from_be_bytes(four))
    };
    Some(number(16)?.max(number(20)?))
}

fn picture(mime: &'static str, bytes: Vec<u8>) -> Result<Content, String> {
    let fits = bytes.len() <= MAX_SENT_BYTES
        && (mime != "image/png" || png_side(&bytes).is_some_and(|side| side <= MAX_SIDE));
    if fits && mime != "image/bmp" {
        return Ok(Content::Picture {
            mime,
            bytes: Arc::new(bytes),
        });
    }
    if !matches!(mime, "image/png" | "image/bmp") {
        return Err("the picture is too large to send".into());
    }
    Ok(Content::Picture {
        mime: "image/png",
        bytes: Arc::new(scaled(&bytes)?),
    })
}

/// Take a file for a message, or say why not.
///
/// # Rules
/// - What the file is comes from its bytes, not from its name.
/// - `path` is where it is on this computer, when it came from there.
pub fn attach(name: &str, path: Option<&Path>, bytes: Vec<u8>) -> Result<Attachment, String> {
    let refuse = |why: &str| format!("{name} was not attached: {why}.");
    let path = path.map(|p| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()));
    let content = if bytes.is_empty() {
        return Err(refuse("the file is empty"));
    } else if let Some(mime) = picture_kind(&bytes) {
        picture(mime, bytes).map_err(|why| refuse(&why))?
    } else if bytes.starts_with(b"%PDF") {
        if bytes.len() <= MAX_PDF_BYTES {
            Content::Pdf(Arc::new(bytes))
        } else if path.is_some() {
            Content::Elsewhere
        } else {
            return Err(refuse("a PDF can be at most 12 MB"));
        }
    } else {
        match String::from_utf8(bytes) {
            Ok(words) if words.len() <= MAX_TEXT_BYTES && !words.contains('\0') => {
                Content::Text(words.into())
            }
            _ if path.is_some() => Content::Elsewhere,
            Ok(_) => return Err(refuse("a text file can be at most 256 KB")),
            Err(_) => return Err(refuse("only pictures, text files and PDFs can be sent")),
        }
    };
    Ok(Attachment {
        name: name.to_string(),
        path,
        content,
    })
}

/// A picture as rows of red, green, blue and opacity bytes, as a clipboard gives it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pixels {
    /// Pixels in a row.
    pub width: u32,
    /// Number of rows.
    pub height: u32,
    /// Four bytes for each pixel, row by row from the top.
    pub rgba: Vec<u8>,
}

/// Take a copied picture for a message, or say why not.
pub fn attach_pixels(name: &str, pixels: Pixels) -> Result<Attachment, String> {
    let refuse = |why: &str| format!("{name} was not attached: {why}.");
    let Pixels {
        width,
        height,
        rgba,
    } = pixels;
    let picture = image::RgbaImage::from_raw(width, height, rgba)
        .filter(|p| p.width() > 0 && p.height() > 0)
        .ok_or_else(|| refuse("the picture could not be read"))?;
    let mut png = Vec::new();
    picture
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| refuse(&e.to_string()))?;
    attach(name, None, png)
}

impl Attachment {
    /// Whether the receiver gets anything of this file.
    pub fn reaches(&self, takes: Takes) -> bool {
        let there = takes.paths && self.path.is_some();
        match self.content {
            Content::Text(_) => true,
            Content::Picture { .. } => takes.pictures || there,
            Content::Pdf(_) => takes.documents || there,
            Content::Elsewhere => there,
        }
    }
}

/// What the message says about its files after the user's words. The text files share `budget`
/// characters in order; what does not fit is cut, and the message says so.
pub fn files_note(files: &[Attachment], takes: Takes, budget: usize) -> String {
    let mut out = String::new();
    let mut left = budget;
    for file in files {
        let name = &file.name;
        let line = match (&file.content, &file.path) {
            (Content::Text(words), _) => {
                let words = words.trim_end();
                let kept: String = words.chars().take(left).collect();
                let missing = words.chars().count() - kept.chars().count();
                left -= kept.chars().count();
                let cut = if missing > 0 {
                    format!(" (cut: {missing} more characters left out)")
                } else {
                    String::new()
                };
                format!("Attached file `{name}`{cut}:\n```\n{kept}\n```")
            }
            (Content::Picture { .. }, _) if takes.pictures => format!("Attached picture: {name}."),
            (Content::Pdf(_), _) if takes.documents => {
                format!("Attached PDF `{name}`: sent with this message as a document.")
            }
            (_, Some(path)) if takes.paths => format!(
                "Attached file `{name}` at {}: read it with your own tools; it is not in this message.",
                path.display()
            ),
            _ => format!("(`{name}` was attached but not sent: this model does not take it.)"),
        };
        out.push_str("\n\n");
        out.push_str(&line);
    }
    out
}

/// The pictures and PDFs as parts of the message, for a receiver that takes them.
pub fn file_parts(files: &[Attachment], takes: Takes) -> Vec<PromptPart> {
    files
        .iter()
        .filter_map(|file| match &file.content {
            Content::Picture { mime, bytes } if takes.pictures => Some(PromptPart::Picture {
                mime: (*mime).to_string(),
                base64: base64(bytes),
            }),
            Content::Pdf(bytes) if takes.documents => Some(PromptPart::Document {
                name: file.name.clone(),
                uri: file_uri(file.path.as_deref().unwrap_or(Path::new(&file.name))),
                mime: "application/pdf".into(),
                base64: base64(bytes),
            }),
            _ => None,
        })
        .collect()
}

/// A `file://` address for a path.
fn file_uri(path: &Path) -> String {
    let mut words = path.to_string_lossy().replace('\\', "/");
    if !words.starts_with('/') {
        words.insert(0, '/');
    }
    let mut out = String::from("file://");
    for b in words.bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~:".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Takes = Takes {
        pictures: true,
        documents: true,
        paths: true,
    };
    const WORDS_ONLY: Takes = Takes {
        pictures: false,
        documents: false,
        paths: false,
    };

    fn png(width: u32, height: u32) -> Result<Vec<u8>, String> {
        let mut out = Vec::new();
        image::DynamicImage::new_rgb8(width, height)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .map_err(|e| e.to_string())?;
        Ok(out)
    }

    #[test]
    fn a_small_picture_goes_as_it_is_and_a_large_one_is_scaled_down() -> Result<(), String> {
        let small = png(100, 50)?;
        let file = attach("small.png", None, small.clone())?;
        assert!(matches!(&file.content, Content::Picture { bytes, .. } if **bytes == small));
        let file = attach("wide.png", None, png(4000, 1000)?)?;
        let Content::Picture { bytes, mime } = &file.content else {
            return Err("not a picture".into());
        };
        assert_eq!((*mime, png_side(bytes)), ("image/png", Some(2048)));
        assert_eq!(file_parts(std::slice::from_ref(&file), ALL).len(), 1);
        assert!(file_parts(std::slice::from_ref(&file), WORDS_ONLY).is_empty());
        assert!(!file.reaches(WORDS_ONLY));
        assert!(files_note(&[file], WORDS_ONLY, 100).contains("not sent"));
        Ok(())
    }

    #[test]
    fn a_copied_picture_becomes_a_png() -> Result<(), String> {
        let pixels = |bytes: usize| Pixels {
            width: 3,
            height: 2,
            rgba: vec![200; bytes],
        };
        let file = attach_pixels("copied.png", pixels(24))?;
        assert!(
            matches!(&file.content, Content::Picture { bytes, .. } if png_side(bytes) == Some(3))
        );
        assert!(attach_pixels("copied.png", pixels(5)).is_err());
        Ok(())
    }

    #[test]
    fn text_shares_the_room_and_says_what_was_cut() -> Result<(), String> {
        let files = [
            attach("a.txt", None, b"12345678".to_vec())?,
            attach("b.txt", None, b"abcdefgh".to_vec())?,
        ];
        let note = files_note(&files, WORDS_ONLY, 10);
        assert!(note.contains("12345678"), "{note}");
        assert!(note.contains("6 more characters left out"), "{note}");
        assert!(note.contains("\nab\n"), "{note}");
        Ok(())
    }

    #[test]
    fn a_file_that_cannot_be_sent_is_refused_with_the_reason() -> Result<(), String> {
        let refused = |name, bytes| attach(name, None, bytes).err().unwrap_or_default();
        assert!(refused("a.txt", Vec::new()).contains("empty"));
        assert!(refused("a.zip", vec![0xff, 0xfe, 0]).contains("only pictures"));
        assert!(refused("a.txt", vec![b'a'; MAX_TEXT_BYTES + 1]).contains("256 KB"));
        assert!(refused("a.png", b"\x89PNG broken".to_vec()).contains("a.png"));
        // An agent on this computer can open it where it is.
        let there = attach("a.zip", Some(Path::new("/x/a b.zip")), vec![0xff, 0xfe, 0])?;
        assert!(there.reaches(ALL) && !there.reaches(WORDS_ONLY));
        assert!(files_note(&[there], ALL, 10).contains("read it with your own tools"));
        Ok(())
    }

    #[test]
    fn a_pdf_goes_as_a_document_with_its_address() -> Result<(), String> {
        let pdf = attach("s.pdf", Some(Path::new("/x/a b.pdf")), b"%PDF-1.7".to_vec())?;
        let parts = file_parts(&[pdf], ALL);
        assert!(
            matches!(&parts[..], [PromptPart::Document { uri, .. }] if uri.ends_with("/x/a%20b.pdf")),
            "{parts:?}"
        );
        Ok(())
    }
}
