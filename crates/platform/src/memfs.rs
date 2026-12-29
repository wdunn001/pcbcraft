//! In-memory [`FileStore`] for unit tests and the browser fallback.

use crate::clock::Clock;
use crate::path::check_logical_path;
use crate::store::{FileMetadata, FileStore, StoreError, check_file_bytes, with_logical_path};
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

#[derive(Clone, Debug)]
struct Entry {
    bytes: Vec<u8>,
    modified_secs: u64,
}

/// In-memory project files keyed by logical path.
pub struct MemFs {
    clock: Box<dyn Clock>,
    inner: Mutex<BTreeMap<String, Entry>>,
}

impl MemFs {
    /// Empty store using `clock` for modification times.
    pub fn new(clock: Box<dyn Clock>) -> Self {
        Self {
            clock,
            inner: Mutex::new(BTreeMap::new()),
        }
    }

    fn now(&self) -> u64 {
        self.clock.now_secs()
    }

    fn lock(&self) -> Result<MutexGuard<'_, BTreeMap<String, Entry>>, StoreError> {
        self.inner
            .lock()
            .map_err(|_| StoreError::Failed("the memory file store lock failed".into()))
    }
}

/// Contract: crates/platform/src/store.rs
impl FileStore for MemFs {
    fn read(&self, path: &str) -> Result<Vec<u8>, StoreError> {
        with_logical_path(path, |p| {
            let map = self.lock()?;
            map.get(p)
                .map(|e| e.bytes.clone())
                .ok_or_else(|| StoreError::NotFound(p.to_string()))
        })
    }

    fn write_atomic(&self, path: &str, bytes: &[u8]) -> Result<(), StoreError> {
        check_file_bytes(bytes)?;
        with_logical_path(path, |p| {
            let mut map = self.lock()?;
            map.insert(
                p.to_string(),
                Entry {
                    bytes: bytes.to_vec(),
                    modified_secs: self.now(),
                },
            );
            Ok(())
        })
    }

    fn list(&self, directory: &str) -> Result<Vec<String>, StoreError> {
        if directory.is_empty() {
            return Err(StoreError::InvalidPath(
                "list directory must be a logical path, not empty".into(),
            ));
        }
        check_logical_path(directory)?;
        let prefix = format!("{directory}/");
        let map = self.lock()?;
        let mut names = Vec::new();
        for key in map.keys() {
            if let Some(rest) = key.strip_prefix(&prefix) {
                if rest.contains('/') {
                    continue;
                }
                names.push(rest.to_string());
            }
        }
        names.sort();
        Ok(names)
    }

    fn exists(&self, path: &str) -> Result<bool, StoreError> {
        with_logical_path(path, |p| {
            let map = self.lock()?;
            Ok(map.contains_key(p))
        })
    }

    fn remove(&self, path: &str) -> Result<(), StoreError> {
        with_logical_path(path, |p| {
            let mut map = self.lock()?;
            map.remove(p)
                .ok_or_else(|| StoreError::NotFound(p.to_string()))?;
            Ok(())
        })
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), StoreError> {
        check_logical_path(from)?;
        check_logical_path(to)?;
        let mut map = self.lock()?;
        if !map.contains_key(from) {
            return Err(StoreError::NotFound(from.to_string()));
        }
        // Refuse before anything is removed, so a refused rename loses nothing.
        if map.contains_key(to) {
            return Err(StoreError::Failed(
                "the destination file already exists".into(),
            ));
        }
        let entry = map
            .remove(from)
            .ok_or_else(|| StoreError::NotFound(from.to_string()))?;
        map.insert(to.to_string(), entry);
        Ok(())
    }

    fn metadata(&self, path: &str) -> Result<FileMetadata, StoreError> {
        with_logical_path(path, |p| {
            let map = self.lock()?;
            map.get(p)
                .map(|e| FileMetadata {
                    len: e.bytes.len(),
                    modified_secs: e.modified_secs,
                })
                .ok_or_else(|| StoreError::NotFound(p.to_string()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use std::sync::Arc;

    #[derive(Clone)]
    struct FixedClock(Arc<Mutex<u64>>);

    impl FixedClock {
        fn at(secs: u64) -> (Self, Self) {
            let shared = Arc::new(Mutex::new(secs));
            (Self(shared.clone()), Self(shared))
        }
    }

    /// Contract: crates/platform/src/clock.rs
    impl Clock for FixedClock {
        fn now_secs(&self) -> u64 {
            self.0.lock().map(|t| *t).unwrap_or(0)
        }
    }

    fn set_time(knob: &FixedClock, secs: u64) {
        if let Ok(mut t) = knob.0.lock() {
            *t = secs;
        }
    }

    #[test]
    fn memfs_round_trips_a_file() -> Result<(), StoreError> {
        let (clock, _) = FixedClock::at(10);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("project/main.pcbcraft", b"hello")?;
        assert_eq!(fs.read("project/main.pcbcraft")?, b"hello");
        Ok(())
    }

    #[test]
    fn memfs_atomic_write_replaces_whole_file() -> Result<(), StoreError> {
        let (clock, _) = FixedClock::at(1);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("a.txt", b"one")?;
        fs.write_atomic("a.txt", b"two-bytes")?;
        assert_eq!(fs.read("a.txt")?, b"two-bytes");
        Ok(())
    }

    #[test]
    fn memfs_rename_and_remove() -> Result<(), StoreError> {
        let (clock, _) = FixedClock::at(1);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("old/name.txt", b"x")?;
        fs.rename("old/name.txt", "new/name.txt")?;
        assert!(!fs.exists("old/name.txt")?);
        assert_eq!(fs.read("new/name.txt")?, b"x");
        fs.remove("new/name.txt")?;
        assert!(!fs.exists("new/name.txt")?);
        Ok(())
    }

    #[test]
    fn a_refused_rename_keeps_both_files() -> Result<(), StoreError> {
        let (clock, _) = FixedClock::at(1);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("source.txt", b"keep")?;
        fs.write_atomic("taken.txt", b"other")?;
        assert!(fs.rename("source.txt", "taken.txt").is_err());
        assert!(fs.rename("source.txt", "source.txt").is_err());
        assert_eq!(fs.read("source.txt")?, b"keep");
        assert_eq!(fs.read("taken.txt")?, b"other");
        Ok(())
    }

    #[test]
    fn memfs_metadata_reports_modified_time() -> Result<(), StoreError> {
        let (clock, knob) = FixedClock::at(100);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("m.txt", b"z")?;
        set_time(&knob, 200);
        fs.write_atomic("m.txt", b"zz")?;
        let meta = fs.metadata("m.txt")?;
        assert_eq!(meta.modified_secs, 200);
        assert_eq!(meta.len, 2);
        Ok(())
    }

    #[test]
    fn memfs_rejects_os_paths() {
        let (clock, _) = FixedClock::at(0);
        let fs = MemFs::new(Box::new(clock));
        assert!(fs.write_atomic("/absolute", b"x").is_err());
        assert!(fs.write_atomic("drop/../secret", b"x").is_err());
    }

    #[test]
    fn memfs_list_returns_sorted_immediate_children() -> Result<(), StoreError> {
        let (clock, _) = FixedClock::at(1);
        let fs = MemFs::new(Box::new(clock));
        fs.write_atomic("dir/a.txt", b"1")?;
        fs.write_atomic("dir/b.txt", b"2")?;
        fs.write_atomic("dir/nested/x.txt", b"3")?;
        fs.write_atomic("other.txt", b"4")?;
        assert_eq!(fs.list("dir")?, vec!["a.txt", "b.txt"]);
        assert!(fs.list("").is_err());
        Ok(())
    }

    #[test]
    fn memfs_rejects_oversize_write() {
        use crate::path::MAX_FILE_BYTES;
        let (clock, _) = FixedClock::at(0);
        let fs = MemFs::new(Box::new(clock));
        let huge = vec![0_u8; MAX_FILE_BYTES + 1];
        assert!(fs.write_atomic("big.bin", &huge).is_err());
    }
}
