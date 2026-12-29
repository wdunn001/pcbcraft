//! Browser datasheet cache: index plus bytes in page storage.

use crate::error::{BrowserCacheError, PageStoreError};
use crate::gate;
use crate::record::CacheRecord;
use serde::{Deserialize, Serialize};

/// Key for the JSON list of [`CacheRecord`] rows.
pub const INDEX_KEY: &str = "pcbcraft.datasheet.index";

/// Default cap on cached PDF bytes in page storage.
pub const CACHE_CAP_BYTES: u64 = gate::BROWSER_PAGE_STORAGE_CAP_BYTES;

/// Rough `localStorage` character budget shared with design recovery and preferences.
pub const PAGE_STORAGE_SHARED_BUDGET_CHARS: usize = 4_500_000;

/// Read and write UTF-8 strings in page storage.
///
/// # Implementations
/// - crates/ui-egui/src/browser/datasheet_browser_store.rs
/// - crates/datasheet/src/browser_cache.rs (`MapStore`, tests)
pub trait StringStore {
    /// Read a value or report why the read failed.
    fn get(&self, key: &str) -> Result<Option<String>, PageStoreError>;
    /// Store a value or report why the write failed.
    fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError>;
    /// Remove a value or report why the remove failed.
    fn remove(&mut self, key: &str) -> Result<(), PageStoreError>;
    /// List keys that start with `prefix` (for index repair after damage).
    fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError>;
}

/// Storage key for the PDF bytes of one digest.
pub fn bytes_key(sha256: &str) -> String {
    format!("pcbcraft.datasheet.bytes.{sha256}")
}

#[derive(Debug, Deserialize, Serialize)]
struct IndexDoc {
    records: Vec<CacheRecord>,
}

fn read_index(store: &mut dyn StringStore) -> Result<Vec<CacheRecord>, BrowserCacheError> {
    let Some(text) = store.get(INDEX_KEY).map_err(BrowserCacheError::Store)? else {
        return Ok(Vec::new());
    };
    let doc: IndexDoc = match serde_json::from_str::<IndexDoc>(&text) {
        Ok(doc) => doc,
        Err(_) => {
            let _ = store.remove(INDEX_KEY);
            let _ = clear_datasheet_blobs(store);
            return Ok(Vec::new());
        }
    };
    Ok(doc.records)
}

fn peek_index(store: &dyn StringStore) -> Result<Vec<CacheRecord>, BrowserCacheError> {
    let Some(text) = store.get(INDEX_KEY).map_err(BrowserCacheError::Store)? else {
        return Ok(Vec::new());
    };
    let doc: IndexDoc = serde_json::from_str(&text).map_err(|_| BrowserCacheError::EncodeIndex)?;
    Ok(doc.records)
}

fn write_index(
    store: &mut dyn StringStore,
    records: &[CacheRecord],
) -> Result<(), BrowserCacheError> {
    let text = serde_json::to_string(&IndexDoc {
        records: records.to_vec(),
    })
    .map_err(|_| BrowserCacheError::EncodeIndex)?;
    store
        .set(INDEX_KEY, &text)
        .map_err(BrowserCacheError::Store)
}

fn encode_bytes(bytes: &[u8]) -> Result<String, BrowserCacheError> {
    Ok(base64::Engine::encode(
        &base64::engine::general_purpose::STANDARD,
        bytes,
    ))
}

fn decode_bytes(text: &str) -> Result<Vec<u8>, BrowserCacheError> {
    base64::Engine::decode(&base64::engine::general_purpose::STANDARD, text.trim())
        .map_err(|_| BrowserCacheError::InvalidCachedBytes)
}

fn storage_weight(raw_pdf_bytes: u64) -> u64 {
    raw_pdf_bytes.saturating_mul(4).div_ceil(3)
}

fn index_blob_total(records: &[CacheRecord]) -> u64 {
    use std::collections::BTreeSet;
    let mut seen = BTreeSet::new();
    records
        .iter()
        .filter(|r| seen.insert(r.sha256.as_str()))
        .map(|r| storage_weight(r.byte_len))
        .sum()
}

fn clear_datasheet_blobs(store: &mut dyn StringStore) -> Result<(), BrowserCacheError> {
    for key in store
        .keys_with_prefix("pcbcraft.datasheet.bytes.")
        .map_err(BrowserCacheError::Store)?
    {
        store.remove(&key).map_err(BrowserCacheError::Store)?;
    }
    Ok(())
}

fn datasheet_prefix_keys(store: &dyn StringStore) -> Result<Vec<String>, BrowserCacheError> {
    store
        .keys_with_prefix("pcbcraft.datasheet.")
        .map_err(BrowserCacheError::Store)
}

/// Total character weight of datasheet index and blob keys in page storage.
pub fn datasheet_storage_weight(store: &dyn StringStore) -> Result<usize, BrowserCacheError> {
    let mut total = 0usize;
    for key in datasheet_prefix_keys(store)? {
        if let Some(value) = store.get(&key).map_err(BrowserCacheError::Store)? {
            total = total.saturating_add(key.len()).saturating_add(value.len());
        }
    }
    Ok(total)
}

fn index_blob_char_weight(
    index: &[CacheRecord],
    encoded_len_for: impl Fn(&str, u64) -> usize,
) -> Result<usize, BrowserCacheError> {
    use std::collections::BTreeSet;
    let text = serde_json::to_string(&IndexDoc {
        records: index.to_vec(),
    })
    .map_err(|_| BrowserCacheError::EncodeIndex)?;
    let mut total = INDEX_KEY.len().saturating_add(text.len());
    let mut seen = BTreeSet::new();
    for r in index {
        if !seen.insert(r.sha256.as_str()) {
            continue;
        }
        let bk = bytes_key(&r.sha256);
        total = total
            .saturating_add(bk.len())
            .saturating_add(encoded_len_for(&r.sha256, r.byte_len));
    }
    Ok(total)
}

fn recovery_shares_page_storage_with_index(
    index: &[CacheRecord],
    recovery_chars: usize,
    new_digest: &str,
    new_encoded_len: usize,
) -> Result<bool, BrowserCacheError> {
    const SLACK: usize = 250_000;
    let cache_chars = index_blob_char_weight(index, |sha, raw_len| {
        if sha == new_digest {
            new_encoded_len
        } else {
            storage_weight(raw_len) as usize
        }
    })?;
    Ok(recovery_chars
        .saturating_add(cache_chars)
        .saturating_add(SLACK)
        <= PAGE_STORAGE_SHARED_BUDGET_CHARS)
}

fn evict_one_lru_index_row(index: &mut Vec<CacheRecord>) -> Option<String> {
    if index.is_empty() {
        return None;
    }
    index.sort_by(|a, b| a.last_used_at.cmp(&b.last_used_at));
    let evicted = index.remove(0);
    let digest = evicted.sha256;
    if index.iter().any(|r| r.sha256 == digest) {
        None
    } else {
        Some(digest)
    }
}

/// Remove the datasheet index and every cached blob.
pub fn clear_all(store: &mut dyn StringStore) -> Result<(), BrowserCacheError> {
    let _ = store.remove(INDEX_KEY);
    clear_datasheet_blobs(store)
}

/// Copy every datasheet cache key and value for rollback after a failed recovery save.
pub fn snapshot_storage(
    store: &dyn StringStore,
) -> Result<std::collections::BTreeMap<String, String>, BrowserCacheError> {
    let mut snap = std::collections::BTreeMap::new();
    for key in datasheet_prefix_keys(store)? {
        if let Some(value) = store.get(&key).map_err(BrowserCacheError::Store)? {
            snap.insert(key, value);
        }
    }
    Ok(snap)
}

/// Put a [`snapshot_storage`] copy back after clearing the cache for recovery.
pub fn restore_storage(
    store: &mut dyn StringStore,
    snap: &std::collections::BTreeMap<String, String>,
) -> Result<(), BrowserCacheError> {
    clear_all(store)?;
    for (key, value) in snap {
        store.set(key, value).map_err(BrowserCacheError::Store)?;
    }
    Ok(())
}

fn evict_one_lru(store: &mut dyn StringStore) -> Result<bool, BrowserCacheError> {
    let mut index = read_index(store)?;
    if index.is_empty() {
        return Ok(false);
    }
    index.sort_by(|a, b| a.last_used_at.cmp(&b.last_used_at));
    let oldest = index.remove(0);
    let digest = oldest.sha256;
    let still_used = index.iter().any(|r| r.sha256 == digest);
    write_index(store, &index)?;
    if !still_used {
        store
            .remove(&bytes_key(&digest))
            .map_err(BrowserCacheError::Store)?;
    }
    Ok(true)
}

/// True when design recovery can share the page storage budget with datasheet cache rows.
pub fn recovery_shares_page_storage_with_cache(recovery_chars: usize) -> bool {
    const SLACK: usize = 250_000;
    recovery_chars.saturating_add(SLACK) <= PAGE_STORAGE_SHARED_BUDGET_CHARS
}

/// Drop least-recently-used cache entries until recovery fits beside them in page storage.
///
/// Design recovery takes priority over cached PDFs. When recovery no longer fits the shared
/// budget estimate with cache slack, the cache is cleared. Otherwise LRU eviction runs while
/// recovery can share the estimate with cache slack, then a full clear if it still does not fit.
pub fn yield_for_recovery(
    store: &mut dyn StringStore,
    recovery_chars: usize,
) -> Result<(), BrowserCacheError> {
    const SLACK: usize = 250_000;
    if !recovery_shares_page_storage_with_cache(recovery_chars) {
        clear_all(store)?;
        return Ok(());
    }
    while recovery_chars
        .saturating_add(datasheet_storage_weight(store)?)
        .saturating_add(SLACK)
        > PAGE_STORAGE_SHARED_BUDGET_CHARS
    {
        if !evict_one_lru(store)? {
            break;
        }
    }
    if recovery_chars
        .saturating_add(datasheet_storage_weight(store)?)
        .saturating_add(SLACK)
        > PAGE_STORAGE_SHARED_BUDGET_CHARS
    {
        clear_all(store)?;
    }
    Ok(())
}

/// Drop least-recently-used records until encoded blobs fit the page storage cap.
fn evict_for_page_storage(records: &mut Vec<CacheRecord>, cap_bytes: u64) -> Vec<String> {
    let mut total = index_blob_total(records);
    if total <= cap_bytes {
        return Vec::new();
    }
    records.sort_by(|a, b| a.last_used_at.cmp(&b.last_used_at));
    let mut removed = Vec::new();
    while total > cap_bytes {
        let Some(oldest) = records.first() else {
            break;
        };
        let digest = oldest.sha256.clone();
        let weight = storage_weight(oldest.byte_len);
        records.remove(0);
        if records.iter().any(|r| r.sha256 == digest) {
            continue;
        }
        total = total.saturating_sub(weight);
        removed.push(digest);
    }
    removed
}

fn remove_blob_if_orphaned(
    store: &mut dyn StringStore,
    index: &[CacheRecord],
    digest: &str,
) -> Result<(), BrowserCacheError> {
    if index.iter().any(|r| r.sha256 == digest) {
        return Ok(());
    }
    store
        .remove(&bytes_key(digest))
        .map_err(BrowserCacheError::Store)
}

fn drop_other_url_rows(index: &mut Vec<CacheRecord>, url: &str, keep_sha: &str) -> Vec<String> {
    let mut orphaned = Vec::new();
    index.retain(|r| {
        if r.source_url.as_deref() == Some(url) && r.sha256 != keep_sha {
            orphaned.push(r.sha256.clone());
            false
        } else {
            true
        }
    });
    orphaned
}

fn too_large_for_page_storage(raw_len: u64) -> bool {
    raw_len > CACHE_CAP_BYTES || storage_weight(raw_len) > CACHE_CAP_BYTES
}

/// Store PDF bytes after validation, refresh the index and evict old entries.
pub fn store_pdf(
    store: &mut dyn StringStore,
    bytes: Vec<u8>,
    source_url: Option<String>,
    now: &str,
    recovery_chars: usize,
) -> Result<CacheRecord, BrowserCacheError> {
    let url = gate::http_url(source_url.as_deref());
    if source_url.as_ref().is_some_and(|s| !s.trim().is_empty()) && url.is_none() {
        return Err(BrowserCacheError::LinkNotStorable);
    }
    gate::validate_pdf_bytes(&bytes).map_err(BrowserCacheError::RejectedPdf)?;
    if !recovery_shares_page_storage_with_cache(recovery_chars) {
        return Err(BrowserCacheError::CannotPersistWithRecovery);
    }
    let sha256 = gate::sha256_hex(&bytes);
    let mut record = CacheRecord::new(sha256, url, None, bytes.len() as u64, now);
    if too_large_for_page_storage(record.byte_len) {
        let raw_max = CACHE_CAP_BYTES.saturating_mul(3).div_ceil(4);
        return Err(BrowserCacheError::PdfTooLarge { raw_max });
    }
    let key = record.sha256.clone();
    let encoded = encode_bytes(&bytes)?;

    let mut index = read_index(store)?;
    let mut url_orphans = Vec::new();
    if let Some(ref link) = record.source_url {
        url_orphans.extend(drop_other_url_rows(&mut index, link, &key));
    }
    if let Some(pos) = index
        .iter()
        .position(|r| r.sha256 == key && r.source_url.as_deref() == record.source_url.as_deref())
    {
        index[pos].touch(now);
        record = index[pos].clone();
    } else if let Some(row) = index.iter().find(|r| r.sha256 == key) {
        let mut extra = row.clone();
        extra.source_url = record.source_url.clone();
        extra.touch(now);
        record = extra.clone();
        index.push(extra);
    } else {
        index.push(record.clone());
    }
    let mut dropped = evict_for_page_storage(&mut index, CACHE_CAP_BYTES);
    if !index.iter().any(|r| r.sha256 == key) {
        return Err(BrowserCacheError::DoesNotFitInCache);
    }
    while !recovery_shares_page_storage_with_index(&index, recovery_chars, &key, encoded.len())? {
        if !index.iter().any(|r| r.sha256 == key) {
            return Err(BrowserCacheError::CannotPersistWithRecovery);
        }
        if let Some(digest) = evict_one_lru_index_row(&mut index) {
            dropped.push(digest);
        }
        if index.is_empty() {
            return Err(BrowserCacheError::CannotPersistWithRecovery);
        }
    }
    if !index.iter().any(|r| r.sha256 == key) {
        return Err(BrowserCacheError::CannotPersistWithRecovery);
    }
    let blob_key = bytes_key(&key);
    let previous_blob = store.get(&blob_key).map_err(BrowserCacheError::Store)?;
    let mut freed: Vec<(String, String)> = Vec::new();
    for digest in dropped {
        let evict_key = bytes_key(&digest);
        if let Some(text) = store.get(&evict_key).map_err(BrowserCacheError::Store)? {
            freed.push((evict_key.clone(), text));
        }
        if store.remove(&evict_key).is_err() {
            for (evict_key, text) in &freed {
                let _ = store.set(evict_key, text);
            }
            return Err(BrowserCacheError::FreeSpaceFailed);
        }
    }
    if store.set(&blob_key, &encoded).is_err() {
        for (evict_key, text) in freed {
            let _ = store.set(&evict_key, &text);
        }
        return Err(BrowserCacheError::BlobWriteFailed);
    }
    if write_index(store, &index).is_err() {
        if let Some(text) = previous_blob {
            let _ = store.set(&blob_key, &text);
        } else {
            let _ = store.remove(&blob_key);
        }
        for (evict_key, text) in freed {
            let _ = store.set(&evict_key, &text);
        }
        return Err(BrowserCacheError::IndexUpdateFailed);
    }
    for digest in url_orphans {
        let _ = remove_blob_if_orphaned(store, &index, &digest);
    }
    Ok(record)
}

/// Drop every cached row for a web address and remove blobs that nothing else uses.
pub fn remove_by_url(store: &mut dyn StringStore, raw_url: &str) -> Result<(), BrowserCacheError> {
    let Some(url) = gate::http_url(Some(raw_url)) else {
        return Ok(());
    };
    let mut index = read_index(store)?;
    let mut orphaned = Vec::new();
    index.retain(|r| {
        if r.source_url.as_deref() == Some(url.as_str()) {
            orphaned.push(r.sha256.clone());
            false
        } else {
            true
        }
    });
    write_index(store, &index)?;
    for digest in orphaned {
        let _ = remove_blob_if_orphaned(store, &index, &digest);
    }
    Ok(())
}

/// True when the index lists a URL.
///
/// Does not read blob keys, decode PDF bytes, or update LRU timestamps (safe to call every frame).
pub fn url_cache_entry_present(
    store: &dyn StringStore,
    raw_url: &str,
) -> Result<bool, BrowserCacheError> {
    let Some(url) = gate::http_url(Some(raw_url)) else {
        return Ok(false);
    };
    let records = peek_index(store).unwrap_or_default();
    Ok(records
        .iter()
        .any(|r| r.source_url.as_deref() == Some(url.as_str())))
}

/// Read cached bytes for a web address when the index lists them.
pub fn load_by_url(
    store: &mut dyn StringStore,
    raw_url: &str,
    now: &str,
) -> Result<Option<Vec<u8>>, BrowserCacheError> {
    let Some(url) = gate::http_url(Some(raw_url)) else {
        return Ok(None);
    };
    let mut index = read_index(store)?;
    let Some(pos) = index
        .iter()
        .position(|r| r.source_url.as_deref() == Some(url.as_str()))
    else {
        return Ok(None);
    };
    index[pos].touch(now);
    let digest = index[pos].sha256.clone();
    let bytes = load_by_digest(store, &digest)?;
    let _ = write_index(store, &index);
    Ok(bytes)
}

/// Read cached bytes by SHA-256 key when the blob is still present.
pub fn load_by_digest(
    store: &dyn StringStore,
    sha256: &str,
) -> Result<Option<Vec<u8>>, BrowserCacheError> {
    let Some(text) = store
        .get(&bytes_key(sha256))
        .map_err(BrowserCacheError::Store)?
    else {
        return Ok(None);
    };
    decode_bytes(&text).map(Some)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    impl From<BrowserCacheError> for String {
        fn from(e: BrowserCacheError) -> Self {
            e.to_string()
        }
    }

    impl From<PageStoreError> for String {
        fn from(e: PageStoreError) -> Self {
            e.to_string()
        }
    }

    struct MapStore(BTreeMap<String, String>);

    struct BlobGetCountStore {
        inner: MapStore,
        blob_gets: std::cell::Cell<usize>,
    }

    struct RefuseBlobWriteStore(MapStore);

    struct RefuseBlobWriteAfterEvictionStore {
        inner: MapStore,
        blob_writes: usize,
    }

    struct RefuseIndexWriteStore {
        inner: MapStore,
        index_writes: usize,
    }

    struct RefuseIndexWriteAfterEvictionStore {
        inner: MapStore,
        index_writes: usize,
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for RefuseIndexWriteAfterEvictionStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            self.inner.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            if key == INDEX_KEY {
                self.index_writes += 1;
                if self.index_writes == 3 {
                    return Err(PageStoreError::Message("page storage is full".into()));
                }
            }
            self.inner.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.inner.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.inner.keys_with_prefix(prefix)
        }
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for RefuseIndexWriteStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            self.inner.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            if key == INDEX_KEY {
                self.index_writes += 1;
                if self.index_writes == 2 {
                    return Err(PageStoreError::Message("page storage is full".into()));
                }
            }
            self.inner.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.inner.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.inner.keys_with_prefix(prefix)
        }
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for RefuseBlobWriteAfterEvictionStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            self.inner.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            if key.starts_with("pcbcraft.datasheet.bytes.") {
                self.blob_writes += 1;
                if self.blob_writes == 3 {
                    return Err(PageStoreError::Message("page storage is full".into()));
                }
            }
            self.inner.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.inner.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.inner.keys_with_prefix(prefix)
        }
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for RefuseBlobWriteStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            self.0.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            if key.starts_with("pcbcraft.datasheet.bytes.") {
                return Err(PageStoreError::Message("page storage is full".into()));
            }
            self.0.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.0.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.0.keys_with_prefix(prefix)
        }
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for BlobGetCountStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            if key.starts_with("pcbcraft.datasheet.bytes.") {
                self.blob_gets.set(self.blob_gets.get().saturating_add(1));
            }
            self.inner.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            self.inner.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.inner.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.inner.keys_with_prefix(prefix)
        }
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for MapStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            Ok(self.0.get(key).cloned())
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            self.0.insert(key.to_owned(), value.to_owned());
            Ok(())
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.0.remove(key);
            Ok(())
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            Ok(self
                .0
                .keys()
                .filter(|k| k.starts_with(prefix))
                .cloned()
                .collect())
        }
    }

    fn sample_pdf() -> Vec<u8> {
        crate::fixture_pdf::one_page_text()
    }

    #[test]
    fn an_ungated_link_is_not_stored_in_the_cache() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let pdf = sample_pdf();
        assert!(
            store_pdf(
                &mut store,
                pdf,
                Some("https://example.com/my part.pdf".to_owned()),
                "2026-01-01T00:00:00Z",
                0,
            )
            .is_err(),
            "whitespace in a link should refuse cache storage"
        );
        assert!(
            store.get(INDEX_KEY)?.is_none(),
            "a refused store should leave the index empty"
        );
        Ok(())
    }

    #[test]
    fn an_oversize_pdf_leaves_the_index_unchanged() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let small = sample_pdf();
        let url_small = "https://example.com/small.pdf";
        store_pdf(
            &mut store,
            small.clone(),
            Some(url_small.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let index_before = store
            .get(INDEX_KEY)?
            .ok_or("index should exist after a store")?;
        let too_large = crate::fixture_pdf::padded_one_page(CACHE_CAP_BYTES as usize + 4096);
        assert!(
            too_large.len() as u64 > CACHE_CAP_BYTES,
            "fixture should exceed the raw byte cap"
        );
        assert!(
            store_pdf(
                &mut store,
                too_large,
                Some("https://example.com/large.pdf".to_owned()),
                "2026-01-02T00:00:00Z",
                0,
            )
            .is_err(),
            "oversize PDFs should be rejected before the index changes"
        );
        let index_after = store
            .get(INDEX_KEY)?
            .ok_or("index should still exist after rejecting an oversize pdf")?;
        assert_eq!(index_before, index_after);
        let loaded = load_by_url(&mut store, url_small, "2026-01-03T00:00:00Z")?
            .ok_or("small cached pdf should still load")?;
        assert_eq!(loaded, small);
        Ok(())
    }

    #[test]
    fn eviction_drops_the_least_recently_used_pdf() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let raw_each = 1024 * 1024;
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        let url_c = "https://example.com/c.pdf";
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "a"),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "b"),
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        load_by_url(&mut store, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("touch should keep the first entry fresh")?;
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "c"),
            Some(url_c.to_owned()),
            "2026-01-04T00:00:00Z",
            0,
        )?;
        assert!(
            load_by_url(&mut store, url_b, "2026-01-05T00:00:00Z")?.is_none(),
            "the entry not touched since insert should leave first"
        );
        load_by_url(&mut store, url_a, "2026-01-05T00:00:00Z")?
            .ok_or("the touched entry should still be cached")?;
        load_by_url(&mut store, url_c, "2026-01-05T00:00:00Z")?
            .ok_or("the newest entry should still be cached")?;
        let bytes_b = crate::fixture_pdf::padded_one_page_labeled(raw_each, "b");
        let digest_b = gate::sha256_hex(&bytes_b);
        assert!(
            store.get(&bytes_key(&digest_b))?.is_none(),
            "evicted blob keys should be removed from page storage"
        );
        Ok(())
    }

    #[test]
    fn a_pdf_between_raw_and_encoded_cap_is_rejected() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let border = (CACHE_CAP_BYTES * 3).div_ceil(4);
        let bytes = crate::fixture_pdf::padded_one_page(border as usize + 1);
        assert!(
            bytes.len() as u64 <= CACHE_CAP_BYTES,
            "fixture should be under the raw byte cap"
        );
        assert!(
            storage_weight(bytes.len() as u64) > CACHE_CAP_BYTES,
            "fixture encoded size should exceed the storage cap"
        );
        assert!(
            store_pdf(
                &mut store,
                bytes,
                Some("https://example.com/border.pdf".to_owned()),
                "2026-01-01T00:00:00Z",
                0,
            )
            .is_err(),
            "PDFs that do not fit once encoded should be rejected"
        );
        assert!(
            store.get(INDEX_KEY)?.is_none(),
            "rejecting a borderline PDF must not write an index"
        );
        Ok(())
    }

    #[test]
    fn remove_by_url_drops_the_link_but_leaves_other_entries() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        let bytes_a = crate::fixture_pdf::padded_one_page_labeled(2048, "a");
        let bytes_b = crate::fixture_pdf::padded_one_page_labeled(2048, "b");
        store_pdf(
            &mut store,
            bytes_a.clone(),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            bytes_b,
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        remove_by_url(&mut store, url_a)?;
        assert!(
            load_by_url(&mut store, url_a, "2026-01-03T00:00:00Z")?.is_none(),
            "remove_by_url should drop the chosen link"
        );
        load_by_url(&mut store, url_b, "2026-01-03T00:00:00Z")?
            .ok_or("other cached links should stay")?;
        Ok(())
    }

    #[test]
    fn storing_a_new_file_for_a_url_replaces_the_old_one() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        let first = crate::fixture_pdf::padded_one_page(4096);
        let second = crate::fixture_pdf::padded_one_page(8192);
        let digest_first = gate::sha256_hex(&first);
        store_pdf(
            &mut store,
            first,
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            second.clone(),
            Some(url.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        let loaded = load_by_url(&mut store, url, "2026-01-03T00:00:00Z")?
            .ok_or("the latest file for a URL should load")?;
        assert_eq!(loaded, second);
        assert!(
            store.get(&bytes_key(&digest_first))?.is_none(),
            "replacing a URL should remove the previous blob"
        );
        Ok(())
    }

    #[test]
    fn a_failed_blob_write_after_eviction_restores_removed_blobs() -> Result<(), String> {
        let mut store = RefuseBlobWriteAfterEvictionStore {
            inner: MapStore(BTreeMap::new()),
            blob_writes: 0,
        };
        let raw_each = 1024 * 1024;
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        let url_c = "https://example.com/c.pdf";
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "a"),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "b"),
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        load_by_url(&mut store, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("touch the first entry before forcing eviction")?;
        assert!(
            store_pdf(
                &mut store,
                crate::fixture_pdf::padded_one_page_labeled(raw_each, "c"),
                Some(url_c.to_owned()),
                "2026-01-04T00:00:00Z",
                0,
            )
            .is_err(),
            "the third blob write should fail once the cache is full"
        );
        load_by_url(&mut store.inner, url_a, "2026-01-05T00:00:00Z")?
            .ok_or("eviction rollback should keep the touched entry")?;
        load_by_url(&mut store.inner, url_b, "2026-01-05T00:00:00Z")?
            .ok_or("eviction rollback should restore the entry that was evicted")?;
        Ok(())
    }

    #[test]
    fn a_failed_blob_write_leaves_the_prior_cache() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url_a = "https://example.com/a.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let index_before = store
            .get(INDEX_KEY)?
            .ok_or("the first store should write an index")?
            .clone();
        let mut refuse = RefuseBlobWriteStore(store);
        assert!(
            store_pdf(
                &mut refuse,
                crate::fixture_pdf::padded_one_page(8192),
                Some("https://example.com/b.pdf".to_owned()),
                "2026-01-02T00:00:00Z",
                0,
            )
            .is_err(),
            "a full page store should report the write failure"
        );
        assert_eq!(
            refuse.0.get(INDEX_KEY)?,
            Some(index_before),
            "a failed write must not change the index"
        );
        load_by_url(&mut refuse.0, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("the first cached file should still load")?;
        Ok(())
    }

    #[test]
    fn a_damaged_index_is_repaired_on_read() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        store.set(INDEX_KEY, "not-json")?;
        store.set(&bytes_key("deadbeef"), "orphan")?;
        assert!(
            load_by_url(
                &mut store,
                "https://example.com/missing.pdf",
                "2026-01-01T00:00:00Z",
            )?
            .is_none(),
            "a broken index should behave like an empty cache"
        );
        assert!(
            store.get(INDEX_KEY)?.is_none(),
            "repair should remove the broken index entry"
        );
        assert!(
            store.get(&bytes_key("deadbeef"))?.is_none(),
            "a broken index should clear orphaned blobs when the index is reset"
        );
        Ok(())
    }

    #[test]
    fn the_same_pdf_can_be_cached_under_two_urls() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let bytes = crate::fixture_pdf::padded_one_page_labeled(8192, "shared");
        let url_a = "https://example.com/part-a.pdf";
        let url_b = "https://example.com/part-b.pdf";
        store_pdf(
            &mut store,
            bytes.clone(),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            bytes.clone(),
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        let from_a = load_by_url(&mut store, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("the first URL should still load the shared PDF")?;
        let from_b = load_by_url(&mut store, url_b, "2026-01-04T00:00:00Z")?
            .ok_or("the second URL should load the same PDF bytes")?;
        assert_eq!(from_a, bytes);
        assert_eq!(from_b, bytes);
        Ok(())
    }

    #[test]
    fn a_cached_datasheet_loads_from_browser_storage() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        let bytes = sample_pdf();
        store_pdf(
            &mut store,
            bytes.clone(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let loaded = load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?
            .ok_or("cached bytes should be present")?;
        assert_eq!(loaded, bytes);
        Ok(())
    }

    #[test]
    fn url_cache_entry_present_lists_a_url_without_reading_blob_keys() -> Result<(), String> {
        let mut store = BlobGetCountStore {
            inner: MapStore(BTreeMap::new()),
            blob_gets: std::cell::Cell::new(0),
        };
        let url = "https://example.com/part.pdf";
        assert!(
            !url_cache_entry_present(&store, url)?,
            "an empty store should not list a URL"
        );
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let blob_reads_before = store.blob_gets.get();
        assert!(
            url_cache_entry_present(&store, url)?,
            "a stored URL should be listed from the index alone"
        );
        url_cache_entry_present(&store, url)?;
        assert_eq!(
            store.blob_gets.get(),
            blob_reads_before,
            "presence checks should not read blob keys"
        );
        Ok(())
    }

    #[test]
    fn yielding_for_recovery_evicts_least_recent_entries_first() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(512 * 1024, "a"),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(512 * 1024, "b"),
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        load_by_url(&mut store, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("touch the older URL so it survives one eviction")?;
        let cache_chars = datasheet_storage_weight(&store)?;
        const SLACK: usize = 250_000;
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS
            .saturating_sub(SLACK)
            .saturating_sub(cache_chars)
            .saturating_add(1);
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url_a, "2026-01-04T00:00:00Z")?.is_some(),
            "yield should drop the least recently used entry, not the whole cache"
        );
        assert!(
            load_by_url(&mut store, url_b, "2026-01-04T00:00:00Z")?.is_none(),
            "the untouched entry should be evicted first for recovery"
        );
        Ok(())
    }

    #[test]
    fn restoring_a_snapshot_puts_evicted_datasheet_rows_back() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let snap = snapshot_storage(&store)?;
        clear_all(&mut store)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_none(),
            "clearing should remove the cached PDF"
        );
        restore_storage(&mut store, &snap)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-03T00:00:00Z")?.is_some(),
            "restore should bring the cached PDF back"
        );
        Ok(())
    }

    #[test]
    fn yielding_for_recovery_keeps_the_cache_when_recovery_fits() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        let cache_chars = datasheet_storage_weight(&store)?;
        const SLACK: usize = 250_000;
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS
            .saturating_sub(SLACK)
            .saturating_sub(cache_chars);
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_some(),
            "yield should leave cached datasheets when recovery already fits"
        );
        Ok(())
    }

    struct CharBudgetStore {
        inner: MapStore,
        max_chars: usize,
    }

    fn store_char_weight(map: &BTreeMap<String, String>) -> usize {
        map.iter()
            .map(|(k, v)| k.len().saturating_add(v.len()))
            .sum()
    }

    /// Contract: crates/datasheet/src/browser_cache.rs
    impl StringStore for CharBudgetStore {
        fn get(&self, key: &str) -> Result<Option<String>, PageStoreError> {
            self.inner.get(key)
        }
        fn set(&mut self, key: &str, value: &str) -> Result<(), PageStoreError> {
            let mut trial = self.inner.0.clone();
            trial.insert(key.to_owned(), value.to_owned());
            if store_char_weight(&trial) > self.max_chars {
                return Err(PageStoreError::Message("page storage is full".into()));
            }
            self.inner.set(key, value)
        }
        fn remove(&mut self, key: &str) -> Result<(), PageStoreError> {
            self.inner.remove(key)
        }
        fn keys_with_prefix(&self, prefix: &str) -> Result<Vec<String>, PageStoreError> {
            self.inner.keys_with_prefix(prefix)
        }
    }

    #[test]
    fn yielding_for_recovery_clears_cache_when_recovery_meets_the_budget_estimate()
    -> Result<(), String> {
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS.saturating_add(50_000);
        let recovery_blob = "x".repeat(recovery_chars);
        let mut store = CharBudgetStore {
            inner: MapStore(BTreeMap::new()),
            max_chars: recovery_chars.saturating_add(100),
        };
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        assert!(
            store.set("recovery", &recovery_blob).is_err(),
            "recovery above the budget estimate should not fit beside cached PDFs in a tight page quota before yield"
        );
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_none(),
            "yield should clear cached PDFs so a large recovery save can use real page storage above the budget estimate"
        );
        store
            .set("recovery", &recovery_blob)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn yielding_for_recovery_clears_the_cache_when_recovery_is_large_but_below_the_budget_cap()
    -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        const SLACK: usize = 250_000;
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS
            .saturating_sub(SLACK)
            .saturating_add(1);
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_none(),
            "yield should drop cached PDFs when a large recovery save needs room below the budget cap"
        );
        Ok(())
    }

    #[test]
    fn yielding_for_recovery_clears_cache_for_a_large_recovery_beside_cache_under_a_loose_quota()
    -> Result<(), String> {
        let recovery_chars = 4_300_000;
        let recovery_blob = "x".repeat(recovery_chars);
        let mut store = CharBudgetStore {
            inner: MapStore(BTreeMap::new()),
            max_chars: recovery_chars.saturating_add(100),
        };
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        assert!(
            store.set("recovery", &recovery_blob).is_err(),
            "recovery should not fit beside cached PDFs in a realistic page quota before yield"
        );
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_none(),
            "yield should clear cached PDFs so recovery can save when the design outranks them"
        );
        store
            .set("recovery", &recovery_blob)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn yielding_for_recovery_clears_cache_so_recovery_fits_a_tight_page_quota() -> Result<(), String>
    {
        const SLACK: usize = 250_000;
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS.saturating_sub(SLACK);
        let recovery_blob = "x".repeat(recovery_chars);
        let mut store = CharBudgetStore {
            inner: MapStore(BTreeMap::new()),
            max_chars: recovery_chars.saturating_add(100),
        };
        let url = "https://example.com/part.pdf";
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        assert!(
            store.set("recovery", &recovery_blob).is_err(),
            "recovery should not fit beside a cached PDF within the tight quota before yield"
        );
        yield_for_recovery(&mut store, recovery_chars)?;
        assert!(
            load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?.is_none(),
            "yield should drop cached PDFs when recovery needs the shared quota"
        );
        store
            .set("recovery", &recovery_blob)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    #[test]
    fn a_failed_index_write_rolls_back_the_new_blob() -> Result<(), String> {
        let mut store = RefuseIndexWriteStore {
            inner: MapStore(BTreeMap::new()),
            index_writes: 0,
        };
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        let bytes_b = crate::fixture_pdf::padded_one_page(8192);
        let digest_b = gate::sha256_hex(&bytes_b);
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        assert!(
            store_pdf(
                &mut store,
                bytes_b,
                Some(url_b.to_owned()),
                "2026-01-02T00:00:00Z",
                0,
            )
            .is_err(),
            "a failing index write should report the failure"
        );
        load_by_url(&mut store.inner, url_a, "2026-01-03T00:00:00Z")?
            .ok_or("the first cached file should still load after index rollback")?;
        assert!(
            load_by_url(&mut store.inner, url_b, "2026-01-03T00:00:00Z")?.is_none(),
            "the second file must not remain indexed when the index write failed"
        );
        assert!(
            store.inner.get(&bytes_key(&digest_b))?.is_none(),
            "a rolled-back blob key must not remain in page storage when the index write failed"
        );
        Ok(())
    }

    #[test]
    fn a_failed_index_write_after_eviction_restores_evicted_blobs() -> Result<(), String> {
        let mut store = RefuseIndexWriteAfterEvictionStore {
            inner: MapStore(BTreeMap::new()),
            index_writes: 0,
        };
        let raw_each = 1024 * 1024;
        let url_a = "https://example.com/a.pdf";
        let url_b = "https://example.com/b.pdf";
        let url_c = "https://example.com/c.pdf";
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "a"),
            Some(url_a.to_owned()),
            "2026-01-01T00:00:00Z",
            0,
        )?;
        store_pdf(
            &mut store,
            crate::fixture_pdf::padded_one_page_labeled(raw_each, "b"),
            Some(url_b.to_owned()),
            "2026-01-02T00:00:00Z",
            0,
        )?;
        assert!(
            store_pdf(
                &mut store,
                crate::fixture_pdf::padded_one_page_labeled(raw_each, "c"),
                Some(url_c.to_owned()),
                "2026-01-04T00:00:00Z",
                0,
            )
            .is_err(),
            "the third index write should fail once eviction made room"
        );
        load_by_url(&mut store.inner, url_a, "2026-01-05T00:00:00Z")?
            .ok_or("eviction rollback should restore the evicted entry")?;
        load_by_url(&mut store.inner, url_b, "2026-01-05T00:00:00Z")?
            .ok_or("eviction rollback should keep the untouched entry")?;
        assert!(
            load_by_url(&mut store.inner, url_c, "2026-01-05T00:00:00Z")?.is_none(),
            "the failed store must not leave the third link indexed"
        );
        Ok(())
    }

    #[test]
    fn a_cache_store_is_refused_when_recovery_cannot_share_page_storage() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        const SLACK: usize = 250_000;
        let recovery_chars = PAGE_STORAGE_SHARED_BUDGET_CHARS
            .saturating_sub(SLACK)
            .saturating_add(1);
        assert_eq!(
            store_pdf(
                &mut store,
                sample_pdf(),
                Some("https://example.com/part.pdf".to_owned()),
                "2026-01-01T00:00:00Z",
                recovery_chars,
            ),
            Err(BrowserCacheError::CannotPersistWithRecovery),
        );
        Ok(())
    }

    #[test]
    fn a_large_pdf_is_not_stored_when_recovery_would_evict_it_on_save() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let recovery_chars = 3_100_000;
        assert_eq!(
            store_pdf(
                &mut store,
                crate::fixture_pdf::padded_one_page(900 * 1024),
                Some("https://example.com/part.pdf".to_owned()),
                "2026-01-01T00:00:00Z",
                recovery_chars,
            ),
            Err(BrowserCacheError::CannotPersistWithRecovery),
        );
        Ok(())
    }

    #[test]
    fn a_stored_pdf_survives_yield_at_the_recovery_size_that_saved_it() -> Result<(), String> {
        let mut store = MapStore(BTreeMap::new());
        let url = "https://example.com/part.pdf";
        let recovery_chars = 100_000;
        store_pdf(
            &mut store,
            sample_pdf(),
            Some(url.to_owned()),
            "2026-01-01T00:00:00Z",
            recovery_chars,
        )?;
        yield_for_recovery(&mut store, recovery_chars)?;
        load_by_url(&mut store, url, "2026-01-02T00:00:00Z")?
            .ok_or("a PDF saved beside recovery should still load after yield at the same size")?;
        Ok(())
    }
}
