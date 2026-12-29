//! Page storage bridge for the browser datasheet cache.

use pcbcraft_datasheet::browser_cache::{self, StringStore};
use pcbcraft_datasheet::{BrowserCacheError, PageStoreError};
#[cfg(not(target_arch = "wasm32"))]
use std::cell::RefCell;
use std::collections::BTreeMap;

#[cfg(not(target_arch = "wasm32"))]
thread_local! {
    static TEST_PAGE_STORE: RefCell<Option<BTreeMap<String, String>>> = const { RefCell::new(None) };
}

struct ActiveStore;

#[cfg(target_arch = "wasm32")]
fn page_store_err(msg: impl Into<String>) -> PageStoreError {
    PageStoreError::Message(msg.into())
}

#[cfg(target_arch = "wasm32")]
fn with_wasm_store<T>(
    f: impl FnOnce(&web_sys::Storage) -> Result<T, PageStoreError>,
) -> Result<T, PageStoreError> {
    let storage = web_sys::window()
        .and_then(|w| w.local_storage().ok().flatten())
        .ok_or_else(|| page_store_err("Page storage is unavailable."))?;
    f(&storage)
}

/// Contract: crates/datasheet/src/browser_cache.rs
impl StringStore for ActiveStore {
    fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
        #[cfg(target_arch = "wasm32")]
        {
            with_wasm_store(|storage| {
                storage
                    .get_item(key)
                    .map_err(|_| page_store_err("Page storage would not read a value."))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            TEST_PAGE_STORE.with(|slot| {
                let guard = slot.borrow();
                Ok(guard.as_ref().and_then(|map| map.get(key).cloned()))
            })
        }
    }

    fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
        #[cfg(target_arch = "wasm32")]
        {
            with_wasm_store(|storage| {
                storage
                    .set_item(key, value)
                    .map_err(|_| page_store_err("Page storage would not keep a value."))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            TEST_PAGE_STORE.with(|slot| {
                let mut guard = slot.borrow_mut();
                if let Some(map) = guard.as_mut() {
                    map.insert(key.to_owned(), value.to_owned());
                }
                Ok(())
            })
        }
    }

    fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
        #[cfg(target_arch = "wasm32")]
        {
            with_wasm_store(|storage| {
                storage
                    .remove_item(key)
                    .map_err(|_| page_store_err("Page storage would not remove a value."))
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            TEST_PAGE_STORE.with(|slot| {
                if let Some(map) = slot.borrow_mut().as_mut() {
                    map.remove(key);
                }
                Ok(())
            })
        }
    }

    fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
        #[cfg(target_arch = "wasm32")]
        {
            with_wasm_store(|storage| {
                let len = storage
                    .length()
                    .map_err(|_| page_store_err("Page storage would not list keys."))?;
                let mut keys = Vec::new();
                for i in 0..len {
                    let key = storage
                        .key(i)
                        .map_err(|_| page_store_err("Page storage would not read a key."))?;
                    if let Some(key) = key.filter(|k| k.starts_with(prefix)) {
                        keys.push(key);
                    }
                }
                Ok(keys)
            })
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            TEST_PAGE_STORE.with(|slot| {
                let guard = slot.borrow();
                Ok(guard
                    .as_ref()
                    .map(|map| {
                        map.keys()
                            .filter(|k| k.starts_with(prefix))
                            .cloned()
                            .collect()
                    })
                    .unwrap_or_default())
            })
        }
    }
}

/// Replace page storage for headless browser stories.
#[cfg(test)]
pub(crate) fn use_test_page_store(map: BTreeMap<String, String>) {
    TEST_PAGE_STORE.with(|slot| *slot.borrow_mut() = Some(map));
}

/// Clear the test page storage hook after a story.
#[cfg(test)]
pub(crate) fn clear_test_page_store() {
    TEST_PAGE_STORE.with(|slot| *slot.borrow_mut() = None);
}

/// List page-storage keys used by the datasheet cache (headless stories).
#[cfg(test)]
pub(crate) fn test_datasheet_cache_keys() -> Result<Vec<String>, PageStoreError> {
    let store = ActiveStore;
    store.keys_with_prefix("pcbcraft.datasheet.")
}

/// List cached PDF blob keys in page storage (headless stories).
#[cfg(test)]
pub(crate) fn test_datasheet_cache_blob_keys() -> Result<Vec<String>, PageStoreError> {
    let store = ActiveStore;
    store.keys_with_prefix("pcbcraft.datasheet.bytes.")
}

fn now_rfc3339() -> String {
    unix_secs_to_rfc3339(pcbcraft_clock::unix_secs())
}

/// Format whole UTC seconds as RFC 3339 for cache timestamps.
fn unix_secs_to_rfc3339(secs: u64) -> String {
    const DAY: u64 = 86_400;
    let (year, month, day) = civil_from_days((secs / DAY) as i64);
    let hour = (secs % DAY) / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn civil_from_days(z: i64) -> (u32, u32, u32) {
    let z = z + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year as u32, month, day)
}

/// Cache PDF bytes when the browser build accepts them.
pub(crate) fn store_pdf(
    bytes: Vec<u8>,
    source_url: Option<&str>,
    recovery_chars: usize,
) -> Result<(), BrowserCacheError> {
    let mut store = ActiveStore;
    let url = source_url.map(str::to_owned);
    browser_cache::store_pdf(&mut store, bytes, url, &now_rfc3339(), recovery_chars)?;
    Ok(())
}

/// Forget cached bytes for a part's web datasheet link.
pub(crate) fn remove_by_url(url: &str) -> Result<(), BrowserCacheError> {
    let mut store = ActiveStore;
    browser_cache::remove_by_url(&mut store, url)
}

/// Load a cached PDF for a part's web datasheet link.
pub(crate) fn load_by_url(url: &str) -> Result<Option<Vec<u8>>, BrowserCacheError> {
    let mut store = ActiveStore;
    browser_cache::load_by_url(&mut store, url, &now_rfc3339())
}

/// Load cached bytes by digest (e2e checks for dropped PDFs).
#[cfg(test)]
pub(crate) fn load_by_digest(sha256: &str) -> Result<Option<Vec<u8>>, BrowserCacheError> {
    let store = ActiveStore;
    browser_cache::load_by_digest(&store, sha256)
}

/// Make room in page storage before writing design recovery JSON.
pub(crate) fn yield_storage_for_recovery(recovery_chars: usize) -> Result<(), BrowserCacheError> {
    let mut store = ActiveStore;
    browser_cache::yield_for_recovery(&mut store, recovery_chars)
}

/// Remove every datasheet cache row and blob from page storage.
pub(crate) fn clear_datasheet_cache() -> Result<(), BrowserCacheError> {
    let mut store = ActiveStore;
    browser_cache::clear_all(&mut store)
}

/// Copy datasheet cache keys from page storage for rollback after a failed recovery save.
pub(crate) fn snapshot_datasheet_cache() -> Result<BTreeMap<String, String>, BrowserCacheError> {
    let store = ActiveStore;
    browser_cache::snapshot_storage(&store)
}

/// Restore a [`snapshot_datasheet_cache`] copy after recovery could not be stored.
pub(crate) fn restore_datasheet_cache(
    snap: &BTreeMap<String, String>,
) -> Result<(), BrowserCacheError> {
    let mut store = ActiveStore;
    browser_cache::restore_storage(&mut store, snap)
}

/// True when the index lists a URL (does not read blob keys).
pub(crate) fn url_cache_entry_present(url: &str) -> Result<bool, BrowserCacheError> {
    let store = ActiveStore;
    browser_cache::url_cache_entry_present(&store, url)
}

/// Turn a datasheet cache error into text for the status line.
pub(crate) fn browser_cache_message(err: &BrowserCacheError) -> String {
    use crate::t;
    match err {
        BrowserCacheError::LinkNotStorable => t!("webfs.datasheet_cache_link_not_storable"),
        BrowserCacheError::RejectedPdf(reason) => reason.clone(),
        BrowserCacheError::PdfTooLarge { raw_max } => {
            t!("webfs.datasheet_cache_too_large", raw_max = raw_max)
        }
        BrowserCacheError::DoesNotFitInCache => t!("webfs.datasheet_cache_no_room"),
        BrowserCacheError::CannotPersistWithRecovery => t!("webfs.datasheet_recovery_too_large"),
        BrowserCacheError::InvalidCachedBytes => t!("webfs.datasheet_cache_invalid_bytes"),
        BrowserCacheError::Store(_)
        | BrowserCacheError::EncodeIndex
        | BrowserCacheError::FreeSpaceFailed
        | BrowserCacheError::BlobWriteFailed
        | BrowserCacheError::IndexUpdateFailed => t!("webfs.datasheet_cache_store_failed"),
    }
}
