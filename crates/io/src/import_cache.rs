//! On-disk cache of converted 3D models under the user cache directory.
use crate::model_compact::{cache_entry_name, decode_compact, encode_compact, source_digest};
use crate::model_load::{
    LOADER_VERSION, LoadedModel, MAX_MODEL_BYTES, ModelError, load_model_with_part,
    model_cache_key_solidcraft_path,
};
use crate::step_read::STEP_TOLERANCE_MM;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn bad(why: &str) -> ModelError {
    ModelError(why.to_string())
}

fn step_tolerance_for_path(path: &str) -> f64 {
    let lower = path.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if matches!(lower.as_str(), "step" | "stp") {
        STEP_TOLERANCE_MM
    } else {
        0.0
    }
}

/// User cache folder for converted models: `pcbcraft/models`.
pub fn default_import_cache_dir_with(
    get: &dyn Fn(&str) -> Option<String>,
    os: &str,
) -> Option<PathBuf> {
    let absolute = |name: &str| {
        get(name)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = match os {
        "windows" => absolute("LOCALAPPDATA")?,
        "macos" => absolute("HOME")?.join("Library").join("Caches"),
        _ => absolute("XDG_CACHE_HOME").or_else(|| absolute("HOME").map(|h| h.join(".cache")))?,
    };
    Some(base.join("pcbcraft").join("models"))
}

/// [`default_import_cache_dir_with`] over the real environment.
pub fn default_import_cache_dir() -> Option<PathBuf> {
    default_import_cache_dir_with(&|n| std::env::var(n).ok(), std::env::consts::OS)
}

/// Disk cache of compact converted models keyed by source hash, loader version and tolerance.
#[derive(Clone)]
pub struct ImportCache {
    root: Option<PathBuf>,
}

impl Default for ImportCache {
    fn default() -> Self {
        Self {
            root: default_import_cache_dir(),
        }
    }
}

impl ImportCache {
    /// Cache rooted at `root`; the folder is created on first write.
    pub fn open(root: PathBuf) -> Self {
        Self { root: Some(root) }
    }

    /// A cache that never touches the disk (tests and wasm).
    pub fn in_memory() -> Self {
        Self { root: None }
    }

    fn is_solidcraft_path(path: &str) -> bool {
        path.rsplit('.')
            .next()
            .is_some_and(|e| e.eq_ignore_ascii_case("solidcraft"))
    }

    /// Digest that names a cache entry: source bytes for plain files,
    /// stub plus STEP sidecar content for companion projects.
    fn entry_digest(path: &str, source: &[u8], cad_part: Option<&str>) -> String {
        if Self::is_solidcraft_path(path) {
            let key = model_cache_key_solidcraft_path(path, source, cad_part);
            return source_digest(key.content_digest.unwrap_or_default().as_bytes());
        }
        match cad_part.filter(|p| !p.is_empty()) {
            None => source_digest(source),
            Some(part) => {
                let key = model_cache_key_solidcraft_path(path, source, Some(part));
                source_digest(key.content_digest.unwrap_or_default().as_bytes())
            }
        }
    }

    fn entry_path(&self, path: &str, source: &[u8], cad_part: Option<&str>) -> Option<PathBuf> {
        let root = self.root.as_ref()?;
        let digest = Self::entry_digest(path, source, cad_part);
        let name = cache_entry_name(&digest, LOADER_VERSION, step_tolerance_for_path(path));
        let shard = digest.get(..2).unwrap_or("00");
        Some(root.join(shard).join(name))
    }

    /// Read a cached compact model when present and valid.
    pub fn get(&self, path: &str, source: &[u8]) -> Option<LoadedModel> {
        self.get_part(path, source, None)
    }

    /// [`ImportCache::get`] for one named part of the file.
    pub fn get_part(
        &self,
        path: &str,
        source: &[u8],
        cad_part: Option<&str>,
    ) -> Option<LoadedModel> {
        let file = self.entry_path(path, source, cad_part)?;
        let bytes = fs::read(&file).ok()?;
        decode_compact(&bytes).ok()
    }

    /// Convert source bytes to a model, using the disk cache when possible.
    pub fn load_or_convert(&self, path: &str, source: &[u8]) -> Result<LoadedModel, ModelError> {
        self.load_or_convert_part(path, source, None)
    }

    /// [`ImportCache::load_or_convert`] for one named part of a multi-part file.
    ///
    /// Two parts of one file are two cache entries, so one never answers for the other.
    pub fn load_or_convert_part(
        &self,
        path: &str,
        source: &[u8],
        cad_part: Option<&str>,
    ) -> Result<LoadedModel, ModelError> {
        if source.len() > MAX_MODEL_BYTES {
            return Err(bad("the model file is over the size limit"));
        }
        if let Some(m) = self.get_part(path, source, cad_part) {
            return Ok(m);
        }
        let model = load_model_with_part(path, source, cad_part)?;
        if let Some(file) = self.entry_path(path, source, cad_part) {
            let digest = Self::entry_digest(path, source, cad_part);
            let compact = encode_compact(
                &model,
                LOADER_VERSION,
                step_tolerance_for_path(path),
                &digest,
            )?;
            if let Some(parent) = file.parent() {
                let _ = fs::create_dir_all(parent);
            }
            let _ = write_atomic(&file, &compact);
        }
        Ok(model)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp = path.with_file_name(format!(".tmp-{}-{n}", std::process::id()));
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all().ok();
    }
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_load::{load_model, load_model_with_part, model_cache_key_solidcraft_path};

    #[test]
    fn second_load_hits_the_disk_cache() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let cache = ImportCache::open(dir.path().to_path_buf());
        let source = include_bytes!("../tests/fixtures/box.step");
        let first = cache.load_or_convert("box.step", source).map_err(|e| e.0)?;
        let digest = source_digest(source);
        let name = cache_entry_name(&digest, LOADER_VERSION, STEP_TOLERANCE_MM);
        let path = dir.path().join(&digest[..2]).join(name);
        assert!(path.is_file(), "the cache file should exist");
        // Date the entry in the past, so a rewrite shows however fast it is.
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        std::fs::File::options()
            .write(true)
            .open(&path)
            .and_then(|f| f.set_modified(old))
            .map_err(|e| e.to_string())?;
        let mtime = path.metadata().map_err(|e| e.to_string())?.modified().ok();
        let second = cache.load_or_convert("box.step", source).map_err(|e| e.0)?;
        assert_eq!(first, second);
        let mtime2 = path.metadata().map_err(|e| e.to_string())?.modified().ok();
        assert_eq!(mtime, mtime2, "a cache hit must not rewrite the file");
        Ok(())
    }

    #[test]
    fn solidcraft_cache_misses_when_step_sidecar_changes() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let cache = ImportCache::open(dir.path().to_path_buf());
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (_proj, _step) =
            crate::companion_cad::write_footprint_body(&def, dir.path(), "pkg", "body", 1.0)
                .map_err(|e| e.to_string())?;
        let stub_path = dir.path().join("pkg.solidcraft");
        let stub = std::fs::read(&stub_path).map_err(|e| e.to_string())?;
        let path = stub_path.to_str().ok_or("path")?;
        let first_digest = {
            let key = model_cache_key_solidcraft_path(path, &stub, None);
            source_digest(key.content_digest.unwrap_or_default().as_bytes())
        };
        let first = cache
            .load_or_convert_part(path, &stub, None)
            .map_err(|e| e.0)?;
        let step_path = dir.path().join("pkg.step");
        std::fs::write(
            &step_path,
            include_bytes!("../tests/fixtures/offset_box.step"),
        )
        .map_err(|e| e.to_string())?;
        let second_digest = {
            let key = model_cache_key_solidcraft_path(path, &stub, None);
            source_digest(key.content_digest.unwrap_or_default().as_bytes())
        };
        assert_ne!(
            first_digest, second_digest,
            "STEP edits change the companion disk-cache key"
        );
        let second = cache
            .load_or_convert_part(path, &stub, None)
            .map_err(|e| e.0)?;
        let direct = load_model_with_part(path, &stub, None).map_err(|e| e.0)?;
        assert_eq!(second, direct, "second load matches an uncached read");
        assert_ne!(
            first.positions, second.positions,
            "a different STEP sidecar changes parsed geometry"
        );
        Ok(())
    }

    #[test]
    fn solidcraft_cache_misses_when_stub_gains_parametric_features() -> Result<(), String> {
        use serde_json::{Value, json};

        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let cache = ImportCache::open(dir.path().to_path_buf());
        let def = pcbcraft_library::FootprintDefinition {
            name: "T".into(),
            pads: vec![pcbcraft_library::FootprintPad {
                number: "1".into(),
                pad_type: "smd".into(),
                shape: "rect".into(),
                position: pcbcraft_geom::Point::new(0.0, 0.0),
                rotation: 0.0,
                size: pcbcraft_geom::Point::new(1.0, 1.0),
                layers: vec!["F.Cu".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        def.validate().map_err(|e| e.to_string())?;
        let (_proj, _step) =
            crate::companion_cad::write_footprint_body(&def, dir.path(), "pkg", "body", 1.0)
                .map_err(|e| e.to_string())?;
        let stub_path = dir.path().join("pkg.solidcraft");
        let stub = std::fs::read(&stub_path).map_err(|e| e.to_string())?;
        let path = stub_path.to_str().ok_or("path")?;
        let _first = cache
            .load_or_convert_part(path, &stub, None)
            .map_err(|e| e.0)?;
        let mut value: Value = serde_json::from_slice(&stub).map_err(|e| e.to_string())?;
        value
            .as_object_mut()
            .ok_or("object")?
            .insert("features".into(), json!([{"id": 1, "type": "sketch"}]));
        let edited = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        std::fs::write(&stub_path, &edited).map_err(|e| e.to_string())?;
        let first_digest = {
            let key = model_cache_key_solidcraft_path(path, &stub, None);
            source_digest(key.content_digest.unwrap_or_default().as_bytes())
        };
        let second_digest = {
            let key = model_cache_key_solidcraft_path(path, &edited, None);
            source_digest(key.content_digest.unwrap_or_default().as_bytes())
        };
        assert_ne!(
            first_digest, second_digest,
            "parametric-only CAD saves change the disk-cache key"
        );
        match cache.load_or_convert_part(path, &edited, None) {
            Err(message) => {
                let text = message.0;
                assert!(
                    text.contains("no display geometry"),
                    "parametric-only stub must not return a cached mesh: {text}"
                );
            }
            Ok(_) => {
                return Err("expected refusal when only parametric features were added".into());
            }
        }
        Ok(())
    }

    #[test]
    fn cache_misses_when_source_bytes_change() -> Result<(), String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        let cache = ImportCache::open(dir.path().to_path_buf());
        let source = include_bytes!("../tests/fixtures/box.step");
        cache.load_or_convert("box.step", source).map_err(|e| e.0)?;
        let mut changed = source.to_vec();
        changed.push(b'\n');
        let again = cache
            .load_or_convert("box.step", &changed)
            .map_err(|e| e.0)?;
        let direct = load_model("box.step", &changed).map_err(|e| e.0)?;
        assert_eq!(again.indices.len(), direct.indices.len());
        Ok(())
    }
}
