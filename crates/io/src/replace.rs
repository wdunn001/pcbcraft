//! Replaces a text file another program owns: whole or not at all, with the version before it
//! kept beside it.
//!
//! # Rules
//! - Refused when the file is not what the caller read. The last look is right before the
//!   replacement; a write in the instant between them can still be lost.
//! - A link stays a link and the file it leads to is replaced; permissions stay.
//!
//! # Dependencies
//! - crates/mcp/src/agent_setup.rs (the caller)
//!
//! # Do not
//! - Use it for designs; `atomic_write` in `lib.rs` is their writer.
use std::io::{Error, ErrorKind, Result, Write};
use std::path::{Path, PathBuf};

/// Replace the text of `path`, which the caller last read as `before` (`None` for no file), and
/// keep that text in `<name>.bak`.
///
/// # Rules
/// - The backup is written first; if that fails the file is not touched.
/// - Other programs share no lock with us, so a write between the last look and the replacement
///   can still be lost. The look comes as late as it can.
pub fn replace_with_backup(path: &Path, before: Option<&str>, text: &str) -> Result<()> {
    let target = match std::fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(e),
    };
    let folder = target
        .parent()
        .ok_or_else(|| Error::new(ErrorKind::InvalidInput, "the file has no folder"))?;
    let unchanged = || -> Result<()> {
        let now = match std::fs::read_to_string(&target) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => return Err(e),
        };
        if now.as_deref() == before {
            return Ok(());
        }
        Err(Error::other(
            "the file changed while it was being edited; try again",
        ))
    };
    unchanged()?;
    let permissions = std::fs::metadata(&target).ok().map(|m| m.permissions());
    let staged = |text: &str| -> Result<tempfile::NamedTempFile> {
        let mut file = tempfile::NamedTempFile::new_in(folder)?;
        file.write_all(text.as_bytes())?;
        if let Some(p) = &permissions {
            file.as_file().set_permissions(p.clone())?;
        }
        file.as_file().sync_all()?;
        Ok(file)
    };
    let next = staged(text)?;
    if let Some(before) = before {
        staged(before)?
            .persist(backup_path(&target))
            .map_err(|e| e.error)?;
    }
    unchanged()?;
    next.persist(&target).map_err(|e| e.error)?;
    Ok(())
}

fn backup_path(target: &Path) -> PathBuf {
    let mut name = target.as_os_str().to_owned();
    name.push(".bak");
    name.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(folder: &Path) -> Result<usize> {
        Ok(std::fs::read_dir(folder)?.count())
    }

    #[test]
    fn the_backup_is_the_file_before_each_change() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.json");
        replace_with_backup(&path, None, "one")?;
        assert_eq!(count(dir.path())?, 1, "nothing to back up yet");
        replace_with_backup(&path, Some("one"), "two")?;
        replace_with_backup(&path, Some("two"), "three")?;
        assert_eq!(std::fs::read_to_string(&path)?, "three");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.json.bak"))?,
            "two"
        );
        assert_eq!(count(dir.path())?, 2, "no temporary files remain");
        Ok(())
    }

    #[test]
    fn an_edit_of_an_outdated_text_is_refused() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.json");
        assert!(replace_with_backup(&path, Some("old"), "stale").is_err());
        std::fs::write(&path, "new")?;
        for before in [Some("old"), None] {
            assert!(replace_with_backup(&path, before, "stale").is_err());
        }
        assert_eq!(std::fs::read_to_string(&path)?, "new");
        assert_eq!(count(dir.path())?, 1);
        Ok(())
    }

    #[test]
    fn a_backup_that_cannot_be_written_leaves_the_file_alone() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("a.json");
        std::fs::write(&path, "one")?;
        std::fs::create_dir(dir.path().join("a.json.bak"))?;
        assert!(replace_with_backup(&path, Some("one"), "two").is_err());
        assert_eq!(std::fs::read_to_string(&path)?, "one");
        assert_eq!(count(dir.path())?, 2);
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay() -> Result<()> {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = tempfile::tempdir()?;
        let (real, link) = (dir.path().join("real.json"), dir.path().join("a.json"));
        std::fs::write(&real, "one")?;
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640))?;
        std::os::unix::fs::symlink("real.json", &link)?;
        replace_with_backup(&link, Some("one"), "two")?;
        assert!(std::fs::symlink_metadata(&link)?.is_symlink());
        assert_eq!(std::fs::read_to_string(&real)?, "two");
        assert_eq!(
            std::fs::metadata(&real)?.permissions().mode() & 0o777,
            0o640
        );
        Ok(())
    }
}
