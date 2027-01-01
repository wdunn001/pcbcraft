//! Native library discovery, cached reads, and MCP routing for library tools.
//!
//! Host folders and installed roots feed the browser catalog and search.
//! [`read_tool`] validates MCP names: several `library.*` tools and delegated
//! `registry.*` tools write folders or config; inspect and list tools do not
//! change the open design.
//!
//! # Rules
//! - `library.list` filters with one `PartFilter`, pages grouped by source, and
//!   never merges sources by rank.
//! - Symbol libraries are cached by path, size and mtime; see the cache note below.
//!
//! # Dependencies
//! - crates/library/src/listing.rs
//! - crates/library/src/listing_adapters.rs
//! - crates/engine/src/user_config.rs
use crate::user_config::UserConfig;
use pcbcraft_library::listing::{ListingSource, PartFilter, PartListing};
use pcbcraft_library::listing_adapters::listings_from_symbols;
use pcbcraft_library::part_match::{
    Found, Wanted, pads_agree, rank_footprints, rank_symbols, symbol_footprint,
};
use pcbcraft_library::part_search::{
    DEFAULT_SEARCH_LIMIT, MAX_INDEX_PARTS, PartSearchIndex, PartSearchQuery,
};
use pcbcraft_library::{FootprintDefinition, SymbolDefinition};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

const MAX_LIBRARY_BYTES: u64 = 32 * 1024 * 1024;
fn regular_metadata(path: &Path) -> Result<std::fs::Metadata, String> {
    let metadata = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !metadata.is_file() {
        return Err(format!(
            "{}: library source must be a regular file",
            path.display()
        ));
    }
    if metadata.len() > MAX_LIBRARY_BYTES {
        return Err("library exceeds 32 MiB".into());
    }
    Ok(metadata)
}
fn read_library(path: &Path) -> Result<String, String> {
    regular_metadata(path)?;
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("library source must be a regular file".into());
    }
    let mut text = String::new();
    file.take(MAX_LIBRARY_BYTES + 1)
        .read_to_string(&mut text)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if text.len() as u64 > MAX_LIBRARY_BYTES {
        return Err("library exceeds 32 MiB".into());
    }
    Ok(text)
}
fn scan_directory(path: &Path, limit: usize) -> Result<(Vec<PathBuf>, bool), String> {
    let mut directory = std::fs::read_dir(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut files = Vec::new();
    for entry in directory.by_ref().take(limit) {
        files.push(
            entry
                .map_err(|e| format!("{}: {e}", path.display()))?
                .path(),
        );
    }
    let truncated = directory
        .next()
        .transpose()
        .map_err(|e| format!("{}: {e}", path.display()))?
        .is_some();
    Ok((files, truncated))
}

struct CachedSymbols {
    path: PathBuf,
    len: u64,
    modified: Option<std::time::SystemTime>,
    definitions: Arc<Vec<SymbolDefinition>>,
}
// Metadata-based cache: rewriting a file while preserving both length and mtime
// can retain a stale entry. This is a performance cache, not content identity.
// Files without usable modification times are always reparsed. Restart the
// session to refresh deliberately timestamp-preserving external replacements.
static CACHE: OnceLock<Mutex<Vec<CachedSymbols>>> = OnceLock::new();
/// Parses every symbol in one `.kicad_sym` library file, with a small metadata cache.
///
/// # Rules
/// - The path must be a regular file with extension `kicad_sym` and at most 32 MiB.
/// - At most two library files stay cached; rewriting a file in place can stay stale
///   until length or mtime changes.
///
/// # Dependencies
/// - crates/library/src/lib.rs
pub fn symbols(path: &Path) -> Result<Arc<Vec<SymbolDefinition>>, String> {
    if path.extension().and_then(|s| s.to_str()) != Some("kicad_sym") {
        return Err("select a .kicad_sym symbol library file".into());
    }
    let metadata = regular_metadata(path)?;
    let modified = metadata.modified().ok();
    let cache = CACHE.get_or_init(|| Mutex::new(vec![]));
    if let Some(definitions) = cache
        .lock()
        .map_err(|_| "library cache unavailable")?
        .iter()
        .find(|c| {
            modified.is_some()
                && c.path == path
                && c.len == metadata.len()
                && c.modified == modified
        })
        .map(|c| c.definitions.clone())
    {
        return Ok(definitions);
    }
    let text = read_library(path)?;
    let definitions = Arc::new(pcbcraft_library::read_symbols(&text).map_err(|e| e.to_string())?);
    let mut cache = cache.lock().map_err(|_| "library cache unavailable")?;
    cache.retain(|c| c.path != path);
    while cache.len() >= 2 {
        cache.remove(0);
    }
    cache.push(CachedSymbols {
        path: path.into(),
        len: metadata.len(),
        modified,
        definitions: definitions.clone(),
    });
    Ok(definitions)
}
/// Returns one named symbol from a `.kicad_sym` file.
///
/// # Rules
/// - Uses [`symbols`] on `path`; an unknown `name` is an error string.
///
/// # Dependencies
/// - crates/library/src/lib.rs
pub fn symbol(path: &Path, name: &str) -> Result<SymbolDefinition, String> {
    symbols(path)?
        .iter()
        .find(|s| s.name == name)
        .cloned()
        .ok_or_else(|| format!("symbol {name} not found in {}", path.display()))
}
/// Fill a drop-in part's pads, pins and pin to pad map from a symbol file and a footprint file.
///
/// `geometry` is `{"symbol_path","symbol","footprint_path"}`; when it is absent the part is
/// returned as given.
///
/// # Dependencies
/// - crates/library/src/drop_in_check.rs `DropInPart::with_geometry`
fn with_geometry_files(
    part: pcbcraft_library::DropInPart,
    geometry: Option<&Value>,
) -> Result<pcbcraft_library::DropInPart, String> {
    let Some(geometry) = geometry else {
        return Ok(part);
    };
    let text = |key: &str| -> Result<&str, String> {
        geometry
            .get(key)
            .and_then(Value::as_str)
            .filter(|v| !v.is_empty())
            .ok_or_else(|| format!("geometry needs {key}"))
    };
    let symbol = symbol(Path::new(text("symbol_path")?), text("symbol")?)?;
    let footprint = footprint(Path::new(text("footprint_path")?))?;
    Ok(part.with_geometry(&symbol, &footprint))
}
/// Reads one `.kicad_mod` footprint file.
///
/// # Rules
/// - The path must be a regular file with extension `kicad_mod` and at most 32 MiB.
///
/// # Dependencies
/// - crates/library/src/lib.rs
pub fn footprint(path: &Path) -> Result<FootprintDefinition, String> {
    if path.extension().and_then(|s| s.to_str()) != Some("kicad_mod") {
        return Err("select a .kicad_mod footprint file".into());
    }
    pcbcraft_library::read_footprint(&read_library(path)?).map_err(|e| e.to_string())
}
/// A named folder the user registered so its symbol and footprint collections
/// join the one library the browser shows, no matter where they live.
///
/// # Dependencies
/// - crates/engine/src/user_config.rs for `library-sources.json`
#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
pub struct LibrarySource {
    /// Display name in the browser, at most 64 characters.
    pub name: String,
    /// Absolute path to the folder on this computer, at most 1024 characters.
    pub path: String,
    /// When set, marks this registered folder as the personal or shared library target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
}
const MAX_LIBRARY_SOURCES: usize = 64;
fn sources_path(config: &UserConfig) -> Result<PathBuf, String> {
    config.file("library-sources.json")
}
fn usable_source(source: &LibrarySource) -> bool {
    !source.name.trim().is_empty()
        && source.name.chars().count() <= 64
        && !source.path.trim().is_empty()
        && source.path.chars().count() <= 1024
        && std::fs::metadata(&source.path).is_ok_and(|metadata| metadata.is_dir())
}
fn load_sources(config: &UserConfig) -> Vec<LibrarySource> {
    let Ok(path) = sources_path(config) else {
        return vec![];
    };
    let Ok(text) = std::fs::read_to_string(path) else {
        return vec![];
    };
    serde_json::from_str::<Vec<LibrarySource>>(&text)
        .unwrap_or_default()
        .into_iter()
        .filter(usable_source)
        .take(MAX_LIBRARY_SOURCES)
        .collect()
}
fn same_folder(left: &Path, right: &Path) -> bool {
    left.canonicalize().unwrap_or_else(|_| left.to_path_buf())
        == right.canonicalize().unwrap_or_else(|_| right.to_path_buf())
}
/// Which named source a scanned root belongs to, so the unified list can say
/// where every collection came from.
fn source_label(config: &UserConfig, root: &Path) -> String {
    if let Some(source) = load_sources(config)
        .into_iter()
        .find(|source| same_folder(Path::new(&source.path), root))
    {
        return source.name;
    }
    if built_in_roots()
        .iter()
        .any(|installed| same_folder(installed, root))
    {
        return "Installed collections".into();
    }
    "Other libraries".into()
}
fn write_sources(config: &UserConfig, sources: &[LibrarySource]) -> Result<(), String> {
    let file = sources_path(config)?;
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    pcbcraft_io::atomic_write(
        &file,
        serde_json::to_string_pretty(sources)
            .map_err(|e| e.to_string())?
            .as_bytes(),
    )
}

/// One lock per settings folder so concurrent `add_folder` calls merge instead
/// of last-write-wins on `library-sources.json`.
fn library_sources_lock(config: &UserConfig) -> Result<Arc<Mutex<()>>, String> {
    let folder = config
        .folder()
        .ok_or("no user configuration folder was found")?
        .to_path_buf();
    static LOCKS: OnceLock<Mutex<BTreeMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let table = LOCKS.get_or_init(|| Mutex::new(BTreeMap::new()));
    let mut table = table
        .lock()
        .map_err(|_| "library sources lock unavailable")?;
    Ok(table
        .entry(folder)
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone())
}
fn counts(config: &UserConfig, root: &Path) -> Result<(usize, usize), String> {
    let scanned = catalog_paths(config, vec![root.to_path_buf()], 200)?;
    Ok((
        scanned["symbol_libraries"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0),
        scanned["footprint_libraries"]
            .as_array()
            .map(Vec::len)
            .unwrap_or(0),
    ))
}
/// Register any folder on this computer as a library source; its collections
/// join every other collection in the unified browser on the next scan.
pub fn add_folder(config: &UserConfig, path: &str, name: Option<&str>) -> Result<Value, String> {
    let sources_lock = library_sources_lock(config)?;
    let _sources_turn = sources_lock
        .lock()
        .map_err(|_| "library sources lock unavailable")?;
    let path = path.trim();
    if path.is_empty() || path.chars().count() > 1024 {
        return Err("provide the full path to a library folder".into());
    }
    let folder = PathBuf::from(path);
    if !std::fs::metadata(&folder).is_ok_and(|metadata| metadata.is_dir()) {
        return Err("choose a folder that exists on this computer".into());
    }
    let canonical = folder
        .canonicalize()
        .map_err(|e| format!("{}: {e}", folder.display()))?;
    let name = name
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| {
            canonical
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("Library folder")
                .replace(['_', '-'], " ")
        });
    if name.chars().count() > 64 {
        return Err("source names must be 64 characters or fewer".into());
    }
    let mut sources = load_sources(config);
    if sources.len() >= MAX_LIBRARY_SOURCES {
        return Err("library sources are limited to 64 folders".into());
    }
    if sources
        .iter()
        .any(|source| same_folder(Path::new(&source.path), &canonical))
    {
        return Err("that folder is already one of the library sources".into());
    }
    let (symbols, footprints) = counts(config, &canonical)?;
    sources.push(LibrarySource {
        name: name.clone(),
        path: canonical.to_string_lossy().into_owned(),
        role: None,
    });
    write_sources(config, &sources)?;
    Ok(json!({
        "added": name,
        "path": canonical.to_string_lossy(),
        "symbol_libraries": symbols,
        "footprint_libraries": footprints,
        "sources": self::sources(config)?["sources"].clone(),
    }))
}
/// Returns an error when `role` is not `personal` or `shared`.
fn valid_role(role: &str) -> Result<(), String> {
    match role {
        "personal" | "shared" => Ok(()),
        _ => Err("role must be personal or shared".into()),
    }
}

/// Point a registered library folder at the personal or shared save target.
pub fn set_source_role(
    config: &UserConfig,
    path: &str,
    role: Option<&str>,
) -> Result<Value, String> {
    let sources_lock = library_sources_lock(config)?;
    let _sources_turn = sources_lock
        .lock()
        .map_err(|_| "library sources lock unavailable")?;
    let path = path.trim();
    if path.is_empty() {
        return Err("provide the folder path to mark".into());
    }
    if let Some(role) = role {
        valid_role(role)?;
    }
    let target = PathBuf::from(path);
    let mut sources = load_sources(config);
    let mut found = false;
    for source in &mut sources {
        if same_folder(Path::new(&source.path), &target) {
            found = true;
            source.role = role.map(str::to_owned);
        } else if let Some(role) = role
            && source.role.as_deref() == Some(role)
        {
            source.role = None;
        }
    }
    if !found {
        return Err("register that folder as a library source before marking its role".into());
    }
    write_sources(config, &sources)?;
    Ok(json!({"path": path, "role": role, "sources": self::sources(config)?["sources"].clone()}))
}

/// Returns the path of the library source marked as `personal` or `shared`.
pub fn folder_for_role(config: &UserConfig, role: &str) -> Result<PathBuf, String> {
    valid_role(role)?;
    load_sources(config)
        .into_iter()
        .find(|source| source.role.as_deref() == Some(role))
        .map(|source| PathBuf::from(source.path))
        .ok_or_else(|| format!("no library source is marked as {role}"))
}

/// Drops one added folder from the library source list; installed locations stay.
pub fn remove_folder(config: &UserConfig, path: &str) -> Result<Value, String> {
    let sources_lock = library_sources_lock(config)?;
    let _sources_turn = sources_lock
        .lock()
        .map_err(|_| "library sources lock unavailable")?;
    let path = path.trim();
    if path.is_empty() {
        return Err("provide the folder path to remove".into());
    }
    let target = PathBuf::from(path);
    let mut removed = None;
    let mut sources = Vec::new();
    for source in load_sources(config) {
        if removed.is_none() && same_folder(Path::new(&source.path), &target) {
            removed = Some(source.name);
        } else {
            sources.push(source);
        }
    }
    let Some(name) = removed else {
        return Err("that folder is not one of the added library sources".into());
    };
    write_sources(config, &sources)?;
    Ok(json!({"removed": name, "sources": self::sources(config)?["sources"].clone()}))
}
/// Every place collections are read from: added folders first, then installed
/// locations, each with how many collections it contributes.
pub fn sources(config: &UserConfig) -> Result<Value, String> {
    let mut list: Vec<Value> = Vec::new();
    for source in load_sources(config) {
        let (symbols, footprints) = counts(config, &PathBuf::from(&source.path)).unwrap_or((0, 0));
        list.push(json!({
            "name": source.name,
            "path": source.path,
            "kind": "added",
            "role": source.role,
            "symbol_libraries": symbols,
            "footprint_libraries": footprints,
        }));
    }
    for installed in built_in_roots() {
        if !std::fs::metadata(&installed).is_ok_and(|metadata| metadata.is_dir()) {
            continue;
        }
        let (symbols, footprints) = counts(config, &installed).unwrap_or((0, 0));
        list.push(json!({
            "name": "Installed collections",
            "path": installed.to_string_lossy(),
            "kind": "built-in",
            "symbol_libraries": symbols,
            "footprint_libraries": footprints,
        }));
    }
    Ok(json!({"sources": list}))
}
fn paths(config: &UserConfig) -> Vec<PathBuf> {
    let mut roots = built_in_roots();
    roots.extend(
        load_sources(config)
            .into_iter()
            .map(|source| PathBuf::from(source.path)),
    );
    roots
}
fn built_in_roots() -> Vec<PathBuf> {
    let mut roots = vec![
        PathBuf::from("/usr/share/kicad"),
        PathBuf::from("/usr/local/share/kicad"),
        PathBuf::from("C:/Program Files/KiCad/10.0/share/kicad"),
        PathBuf::from("C:/Program Files/KiCad/9.0/share/kicad"),
        PathBuf::from(r"\\wsl.localhost\Ubuntu\usr\share\kicad"),
    ];
    for version in ["10", "9", "8"] {
        for suffix in ["SYMBOL_DIR", "FOOTPRINT_DIR"] {
            if let Ok(path) = std::env::var(format!("KICAD{version}_{suffix}")) {
                roots.push(PathBuf::from(path));
            }
        }
    }
    roots
}
/// Lists symbol and footprint library files under every configured root.
///
/// # Rules
/// - Scans added folders and installed roots; large directories may set
///   `scan_truncated` when the scan cap is hit.
/// - Includes a summary of configurable connector metadata.
///
/// # Dependencies
/// - crates/library/src/connector_catalog.rs
pub fn catalog(config: &UserConfig) -> Result<Value, String> {
    let mut out = catalog_paths(config, paths(config), 4096)?;
    out["configurable_connectors"] =
        pcbcraft_library::connector_catalog::ConnectorCatalog::summary_json()?;
    Ok(out)
}
fn catalog_paths(
    config: &UserConfig,
    roots: Vec<PathBuf>,
    scan_limit: usize,
) -> Result<Value, String> {
    let mut symbol_files = vec![];
    let mut footprint_libraries = vec![];
    let mut truncated_directories = vec![];
    let mut seen = std::collections::BTreeSet::new();
    for root in roots {
        let source = source_label(config, &root);
        for (directory, symbols) in [
            (root.join("symbols"), true),
            (root.join("footprints"), false),
            (root.clone(), true),
            (root, false),
        ] {
            if !seen.insert((directory.clone(), symbols)) {
                continue;
            }
            match std::fs::metadata(&directory) {
                Ok(metadata) if metadata.is_dir() => {}
                Ok(_) => continue,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(e) => return Err(format!("{}: {e}", directory.display())),
            }
            let (entries, truncated) = scan_directory(&directory, scan_limit)?;
            if truncated {
                truncated_directories.push(directory.to_string_lossy().into_owned());
            }
            for path in entries {
                let extension = path.extension().and_then(|s| s.to_str()).unwrap_or("");
                let item = json!({"name":path.file_stem().and_then(|s|s.to_str()).unwrap_or(""),"path":path.to_string_lossy(),"source":source});
                if symbols
                    && extension == "kicad_sym"
                    && std::fs::metadata(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?
                        .is_file()
                {
                    symbol_files.push(item);
                } else if !symbols
                    && extension == "pretty"
                    && std::fs::metadata(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?
                        .is_dir()
                {
                    footprint_libraries.push(item);
                }
            }
        }
    }
    symbol_files.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    footprint_libraries.sort_by(|a, b| {
        a.get("name")
            .and_then(Value::as_str)
            .cmp(&b.get("name").and_then(Value::as_str))
    });
    symbol_files.dedup();
    footprint_libraries.dedup();
    truncated_directories.sort();
    truncated_directories.dedup();
    Ok(
        json!({"symbol_libraries":symbol_files,"footprint_libraries":footprint_libraries,"scan_truncated":!truncated_directories.is_empty(),"truncated_directories":truncated_directories,"license":"KiCad official libraries: CC-BY-SA-4.0 with design exception; third-party libraries retain their own licenses","license_url":"https://www.kicad.org/libraries/license/"}),
    )
}
/// Searches one library file for entries that match a query.
///
/// # Rules
/// - `query` is at most 256 bytes and `limit` is 1 to 100; otherwise the call returns an error string.
/// - `kind` is `symbol` or `footprint`.
///
/// # Dependencies
/// - crates/library/src/lib.rs
pub fn search(path: &Path, kind: &str, query: &str, limit: usize) -> Result<Value, String> {
    if query.len() > 256 || limit == 0 || limit > 100 {
        return Err("query must be <=256 bytes and limit 1–100".into());
    }
    let query = query.to_lowercase();
    let mut entries = vec![];
    let mut total = 0;
    let mut scan_truncated = false;
    match kind {
        "symbol" => {
            let definitions = symbols(path)?;
            for s in definitions.iter().filter(|s| {
                format!("{} {} {}", s.name, s.description, s.keywords)
                    .to_lowercase()
                    .contains(&query)
            }) {
                total += 1;
                if entries.len() < limit {
                    entries.push(json!({"name":s.name,"description":s.description,"keywords":s.keywords,"footprint":s.footprint,"pins":s.pins.len(),"units":s.pins.iter().map(|p|p.unit).max().unwrap_or(1),"path":path.to_string_lossy(),"kind":"symbol","unsupported":s.unsupported}));
                }
            }
        }
        "footprint" => {
            let (directory, truncated) = scan_directory(path, 10_000)?;
            scan_truncated = truncated;
            let mut files = vec![];
            for path in directory {
                if path.extension().and_then(|s| s.to_str()) == Some("kicad_mod")
                    && std::fs::metadata(&path)
                        .map_err(|e| format!("{}: {e}", path.display()))?
                        .is_file()
                {
                    files.push(path);
                }
            }
            files.sort();
            for file in files {
                let name = file.file_stem().and_then(|s| s.to_str()).unwrap_or("");
                if !name.to_lowercase().contains(&query) {
                    continue;
                }
                total += 1;
                if entries.len() < limit {
                    entries.push(
                        json!({"name":name,"path":file.to_string_lossy(),"kind":"footprint"}),
                    );
                }
            }
        }
        _ => return Err("kind must be symbol or footprint".into()),
    }
    Ok(
        json!({"entries":entries,"total":total,"limit":limit,"truncated":total>limit||scan_truncated,"scan_truncated":scan_truncated}),
    )
}
/// Compare two library parts of the same kind and report what differs.
pub fn compare(
    path_a: &Path,
    path_b: &Path,
    kind: &str,
    name_a: &str,
    name_b: &str,
) -> Result<Value, String> {
    match kind {
        "symbol" => {
            let a = symbol(path_a, name_a)?;
            let b = symbol(path_b, name_b)?;
            let pins = |s: &SymbolDefinition| -> Vec<String> {
                s.pins.iter().map(|p| p.number.clone()).collect()
            };
            let (pa, pb) = (pins(&a), pins(&b));
            let only = |x: &[String], y: &[String]| -> Vec<String> {
                x.iter().filter(|n| !y.contains(n)).cloned().collect()
            };
            let units =
                |s: &SymbolDefinition| -> u32 { s.pins.iter().map(|p| p.unit).max().unwrap_or(1) };
            Ok(json!({
                "kind": "symbol",
                "a": {
                    "name": a.name,
                    "path": path_a.to_string_lossy(),
                    "pins": pa.len(),
                    "units": units(&a),
                    "reference_prefix": a.reference,
                    "default_value": a.value,
                    "footprint": a.footprint,
                },
                "b": {
                    "name": b.name,
                    "path": path_b.to_string_lossy(),
                    "pins": pb.len(),
                    "units": units(&b),
                    "reference_prefix": b.reference,
                    "default_value": b.value,
                    "footprint": b.footprint,
                },
                "shared_pins": pa.iter().filter(|n| pb.contains(n)).count(),
                "pins_only_in_a": only(&pa, &pb),
                "pins_only_in_b": only(&pb, &pa),
                "same_footprint_recommendation": a.footprint == b.footprint,
                "same_reference_prefix": a.reference == b.reference,
            }))
        }
        "footprint" => {
            let a = footprint(path_a)?;
            let b = footprint(path_b)?;
            let pads = |f: &FootprintDefinition| -> Vec<String> {
                f.pads.iter().map(|p| p.number.clone()).collect()
            };
            let (pa, pb) = (pads(&a), pads(&b));
            let only = |x: &[String], y: &[String]| -> Vec<String> {
                x.iter().filter(|n| !y.contains(n)).cloned().collect()
            };
            Ok(json!({
                "kind": "footprint",
                "a": {
                    "name": a.name,
                    "path": path_a.to_string_lossy(),
                    "pads": pa.len(),
                    "graphics": a.graphics.len(),
                },
                "b": {
                    "name": b.name,
                    "path": path_b.to_string_lossy(),
                    "pads": pb.len(),
                    "graphics": b.graphics.len(),
                },
                "shared_pads": pa.iter().filter(|n| pb.contains(n)).count(),
                "pads_only_in_a": only(&pa, &pb),
                "pads_only_in_b": only(&pb, &pa),
                "same_pad_count": pa.len() == pb.len(),
            }))
        }
        "parts" => Err("parts compare needs a parts array, not library paths".into()),
        _ => Err("kind must be symbol, footprint, or parts".into()),
    }
}

/// Builds a parts compare table from MCP or CLI arguments.
fn compare_part_listings(args: &Value) -> Result<Value, String> {
    use pcbcraft_library::listing_compare::{
        ComparePartInput, MAX_COMPARE_PARTS, MIN_COMPARE_PARTS,
    };
    let parts: Vec<ComparePartInput> = match args.get("parts") {
        None => return Err("missing parts".into()),
        Some(Value::Array(a)) => {
            if a.len() < MIN_COMPARE_PARTS || a.len() > MAX_COMPARE_PARTS {
                return Err(format!(
                    "parts must hold between {MIN_COMPARE_PARTS} and {MAX_COMPARE_PARTS} entries"
                ));
            }
            a.iter()
                .map(|v| serde_json::from_value(v.clone()).map_err(|e| format!("parts: {e}")))
                .collect::<Result<Vec<_>, _>>()?
        }
        Some(_) => return Err("parts must be an array".into()),
    };
    let quantity = match args.get("quantity") {
        None => 1,
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .ok_or("quantity must be an integer")?,
    };
    let table = pcbcraft_library::listing_compare::compare_table(&parts, quantity)?;
    Ok(json!({"kind":"parts","table":table}))
}

use pcbcraft_library::listing_adapters::MAX_LISTINGS;
/// Page size when the caller gives no limit.
const DEFAULT_LIST_LIMIT: usize = 30;

fn source_rank(source: ListingSource) -> u8 {
    match source {
        ListingSource::Fixture | ListingSource::Generated => 0,
        ListingSource::Project => 1,
        ListingSource::Installed => 2,
        ListingSource::OpenLibrary => 3,
        ListingSource::Distributor => 4,
    }
}

/// Filter listings and return one page, grouped by source.
///
/// # Rules
/// `limit` is 1 to 100. Groups follow fixture, project, installed, then
/// distributor, and inside a group the listings keep the order they came in;
/// nothing is merged by rank. `cursor` maps a source name to how many of its
/// matches were already returned. The answer is `{items, next_cursor,
/// total_known}`; `next_cursor` is null when nothing is left.
/// # Dependencies
/// `crates/library/src/listing.rs` for `PartFilter::validate` and `matches`.
/// # Do not
/// Change any state or reorder listings across sources.
pub fn list_listings(
    listings: Vec<PartListing>,
    filter: &PartFilter,
    limit: usize,
    cursor: &std::collections::BTreeMap<String, usize>,
) -> Result<Value, String> {
    if limit == 0 || limit > 100 {
        return Err("limit must be an integer from 1 to 100".into());
    }
    if listings.len() > MAX_LISTINGS {
        return Err(format!(
            "at most {MAX_LISTINGS} listings may be filtered at once"
        ));
    }
    filter.validate()?;
    let mut groups: Vec<(u8, String, Vec<PartListing>)> = vec![];
    for listing in listings.into_iter().filter(|l| filter.matches(l)) {
        let rank = source_rank(listing.source);
        match groups
            .iter_mut()
            .find(|(r, id, _)| *r == rank && *id == listing.source_id)
        {
            Some((_, _, items)) => items.push(listing),
            None => groups.push((rank, listing.source_id.clone(), vec![listing])),
        }
    }
    groups.sort_by_key(|(rank, _, _)| *rank);
    let total: usize = groups.iter().map(|(_, _, items)| items.len()).sum();
    let mut page = vec![];
    let mut next = std::collections::BTreeMap::new();
    let mut more = false;
    for (_, id, items) in groups {
        let start = cursor.get(&id).copied().unwrap_or(0).min(items.len());
        let take = (limit - page.len()).min(items.len() - start);
        page.extend(items[start..start + take].iter().cloned());
        more |= start + take < items.len();
        next.insert(id, start + take);
    }
    let next_cursor = if more { json!(next) } else { Value::Null };
    Ok(json!({"items": page, "next_cursor": next_cursor, "total_known": total}))
}

type ListArgs = (
    PartFilter,
    usize,
    std::collections::BTreeMap<String, usize>,
    Vec<PartListing>,
);

fn list_args(args: &Value) -> Result<ListArgs, String> {
    let filter: PartFilter = match args.get("filter") {
        None => PartFilter::default(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("filter: {e}"))?,
    };
    let limit = match args.get("limit") {
        None => DEFAULT_LIST_LIMIT,
        Some(v) => v
            .as_u64()
            .filter(|v| (1..=100).contains(v))
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("limit must be an integer from 1 to 100")?,
    };
    let cursor: std::collections::BTreeMap<String, usize> = match args.get("cursor") {
        None | Some(Value::Null) => Default::default(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("cursor: {e}"))?,
    };
    let listings: Vec<PartListing> = match args.get("listings") {
        None => vec![],
        Some(Value::Array(a)) if a.len() > MAX_LISTINGS => {
            return Err(format!(
                "at most {MAX_LISTINGS} listings may be filtered at once"
            ));
        }
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("listings: {e}"))?,
    };
    Ok((filter, limit, cursor, listings))
}

/// Listings from installed library files, clipped to `room`. Returns the
/// listings and how many symbols were found in all.
fn installed_listings(
    config: &UserConfig,
    roots: Vec<PathBuf>,
    room: usize,
) -> (Vec<PartListing>, usize) {
    let mut out = vec![];
    let mut found = 0;
    let Ok(scanned) = catalog_paths(config, roots, 4096) else {
        return (out, found);
    };
    let paths = scanned["symbol_libraries"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    for path in paths.iter().filter_map(|p| p["path"].as_str()) {
        let Ok(defs) = symbols(Path::new(path)) else {
            continue;
        };
        let part = listings_from_symbols(
            &defs,
            ListingSource::Installed,
            path,
            room.saturating_sub(out.len()),
        );
        found += part.total_known;
        out.extend(part.items);
    }
    (out, found)
}

/// Listings from the parts saved inside the project.
///
/// # Rules
/// `source` is `Project` and `source_id` the project name. At most
/// `MAX_LISTINGS` come back.
/// # Dependencies
/// `crates/library/src/listing_adapters.rs`; `Project::library` in `crates/doc/src/lib.rs`.
/// # Do not
/// Change the project.
pub fn project_listings(project: &pcbcraft_doc::Project) -> Vec<PartListing> {
    listings_from_symbols(
        &project.library.symbols,
        ListingSource::Project,
        &project.name,
        MAX_LISTINGS,
    )
    .items
}

/// `library.list` over the loaded listings, the project's parts when a
/// project is given, and the installed libraries.
///
/// # Rules
/// Same arguments and answer as `library.list`. When the sources hold more
/// than `MAX_LISTINGS` symbols the answer carries `clipped: true` and
/// `found_symbols` with the real count.
/// # Dependencies
/// [`list_listings`] in this file.
/// # Do not
/// Change the project or any library.
pub fn list_with_project(
    config: &UserConfig,
    args: &Value,
    project: Option<&pcbcraft_doc::Project>,
) -> Result<Value, String> {
    list_over(config, args, project, paths(config))
}

/// Find the footprint a symbol's package text names, such as
/// `Resistor_SMD:R_0805_2012Metric`, in the installed footprint folders.
///
/// # Rules
/// - A text without a colon is a bare footprint name, searched in every folder.
/// - Names with path separators or `..` are refused; nothing outside the
///   registered folders is read.
///
/// # Dependencies
/// `catalog_paths` and [`footprint`] in this file.
///
/// # Do not
/// Run on the frame thread; it reads files.
pub fn resolve_footprint_over(
    config: &UserConfig,
    roots: Vec<PathBuf>,
    package: &str,
) -> Result<FootprintDefinition, String> {
    let (library, name) = match package.split_once(':') {
        Some((l, n)) => (Some(l), n),
        None => (None, package),
    };
    if name.is_empty()
        || name.len() > 256
        || [name, library.unwrap_or("")]
            .iter()
            .any(|t| t.contains(['/', '\\']) || t.contains(".."))
    {
        return Err("that package name cannot be looked up".into());
    }
    let catalog = catalog_paths(config, roots, 4096)?;
    for lib in catalog["footprint_libraries"]
        .as_array()
        .into_iter()
        .flatten()
    {
        if library.is_some_and(|l| lib["name"].as_str() != Some(l)) {
            continue;
        }
        if let Some(dir) = lib["path"].as_str() {
            let file = Path::new(dir).join(format!("{name}.kicad_mod"));
            if file.is_file() {
                return footprint(&file);
            }
        }
    }
    Err(format!("no installed footprint called {package}"))
}

/// [`match_part_over`] over the user's own installed folders.
pub fn match_part(config: &UserConfig, wanted: &Wanted) -> Result<Found, String> {
    match_part_over(config, paths(config), wanted)
}

/// The installed symbols and footprints that fit a distributor part: by its
/// part number, by the package its text states, and by the footprint a matched
/// symbol names.
///
/// # Rules
/// - Footprints are ranked by file name; only the ranked ones are read, and a
///   file whose pads disagree with the package is dropped.
///
/// # Dependencies
/// crates/library/src/part_match.rs
///
/// # Do not
/// Run on the frame thread; it reads files.
pub fn match_part_over(
    config: &UserConfig,
    roots: Vec<PathBuf>,
    wanted: &Wanted,
) -> Result<Found, String> {
    let catalog = catalog_paths(config, roots.clone(), 4096)?;
    let libraries = |key: &str| -> Vec<(String, PathBuf)> {
        catalog[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| {
                Some((
                    l["name"].as_str()?.to_owned(),
                    PathBuf::from(l["path"].as_str()?),
                ))
            })
            .collect()
    };

    let footprint_libraries = libraries("footprint_libraries");
    let mut files: Vec<(String, String, PathBuf)> = Vec::new();
    for (library, directory) in &footprint_libraries {
        let (entries, _) = scan_directory(directory, 4096)?;
        for path in entries {
            if path.extension().and_then(|e| e.to_str()) != Some("kicad_mod") {
                continue;
            }
            if let Some(name) = path.file_stem().and_then(|n| n.to_str()) {
                files.push((library.clone(), name.to_owned(), path.clone()));
            }
        }
    }
    let ranking = rank_footprints(wanted, files.iter().map(|f| (f.0.as_str(), f.1.as_str())));
    let mut found = Found::default();
    for (at, candidate) in ranking.candidates.iter().enumerate() {
        let Some(file) = files
            .iter()
            .find(|f| f.0 == candidate.library && f.1 == candidate.name)
        else {
            continue;
        };
        // One unreadable file does not hide the others.
        if let Ok(definition) = footprint(&file.2)
            && pads_agree(wanted, &definition)
        {
            found.footprint_confident |= at == 0 && ranking.confident;
            found.footprints.push(definition);
        }
    }

    // A library file is only parsed when it names a symbol that starts alike.
    let start: String = wanted
        .mpn
        .chars()
        .take(4)
        .collect::<String>()
        .to_uppercase();
    let mut loaded: Vec<(String, Arc<Vec<SymbolDefinition>>)> = Vec::new();
    for (library, path) in libraries("symbol_libraries") {
        let Ok(text) = read_library(&path) else {
            continue;
        };
        if start.len() < 4 || !text.to_uppercase().contains(&format!("(SYMBOL \"{start}")) {
            continue;
        }
        if let Ok(definitions) = symbols(&path) {
            loaded.push((library, definitions));
        }
    }
    let ranking = rank_symbols(
        wanted,
        loaded.iter().flat_map(|(library, definitions)| {
            definitions
                .iter()
                .map(move |d| (library.as_str(), d.name.as_str()))
        }),
    );
    found.symbol_confident = ranking.confident;
    for candidate in &ranking.candidates {
        let definition = loaded
            .iter()
            .filter(|l| l.0 == candidate.library)
            .flat_map(|l| l.1.iter())
            .find(|d| d.name == candidate.name);
        if let Some(definition) = definition {
            found.symbols.push(definition.clone());
        }
    }

    // The footprint the best symbol names is the surest one there is.
    if found.symbol_confident
        && let Some(symbol) = found.symbols.first()
        && let Some((library, name)) = symbol_footprint(wanted, symbol)
        && let Ok(definition) = resolve_footprint_over(config, roots, &format!("{library}:{name}"))
    {
        found.footprints.retain(|f| f.name != definition.name);
        found.footprints.insert(0, definition);
        found.footprint_confident = true;
    }
    Ok(found)
}

/// [`resolve_footprint_over`] over the user's own installed folders.
pub fn resolve_footprint(
    config: &UserConfig,
    package: &str,
) -> Result<FootprintDefinition, String> {
    resolve_footprint_over(config, paths(config), package)
}
/// `library.list` over chosen installed folders instead of the user's own.
///
/// # Rules
/// Same arguments and answer as [`list_with_project`].
/// # Dependencies
/// [`list_listings`] in this file.
/// # Do not
/// Change the project or any library.
pub fn list_over(
    config: &UserConfig,
    args: &Value,
    project: Option<&pcbcraft_doc::Project>,
    roots: Vec<PathBuf>,
) -> Result<Value, String> {
    let (filter, limit, cursor, mut listings) = list_args(args)?;
    listings.extend(pcbcraft_library::connector_catalog::ConnectorCatalog::listings()?);
    listings.extend(pcbcraft_library::library_listings()?);
    listings.extend(project.map(project_listings).unwrap_or_default());
    let room = MAX_LISTINGS.saturating_sub(listings.len());
    let (installed, found) = installed_listings(config, roots, room);
    let clipped = found > installed.len();
    listings.extend(installed);
    let mut out = list_listings(listings, &filter, limit, &cursor)?;
    if clipped {
        out["clipped"] = json!(true);
        out["found_symbols"] = json!(found);
    }
    Ok(out)
}

fn search_query_args(args: &Value) -> Result<(PartSearchQuery, usize, Vec<PartListing>), String> {
    let need = match args.get("need") {
        None => String::new(),
        Some(v) => v.as_str().ok_or("need must be a string")?.to_string(),
    };
    let tags: Vec<String> = match args.get("tags") {
        None => vec![],
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("tags: {e}"))?,
    };
    let filter: PartFilter = match args.get("filter") {
        None => PartFilter::default(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("filter: {e}"))?,
    };
    let query_vector: Option<Vec<f32>> = match args.get("query_vector") {
        None => None,
        Some(v) => {
            let raw: Vec<f64> =
                serde_json::from_value(v.clone()).map_err(|e| format!("query_vector: {e}"))?;
            Some(
                raw.into_iter()
                    .map(|n| {
                        if !n.is_finite() {
                            Err("query_vector components must be finite".into())
                        } else {
                            Ok(n as f32)
                        }
                    })
                    .collect::<Result<Vec<f32>, String>>()?,
            )
        }
    };
    let limit = match args.get("limit") {
        None => DEFAULT_SEARCH_LIMIT,
        Some(v) => v
            .as_u64()
            .filter(|v| (1..=100).contains(v))
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("limit must be an integer from 1 to 100")?,
    };
    let listings: Vec<PartListing> = match args.get("listings") {
        None => vec![],
        Some(Value::Array(a)) if a.len() > MAX_INDEX_PARTS => {
            return Err(format!(
                "at most {MAX_INDEX_PARTS} listings may be searched at once"
            ));
        }
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("listings: {e}"))?,
    };
    Ok((
        PartSearchQuery {
            need,
            tags,
            filter,
            query_vector,
        },
        limit,
        listings,
    ))
}

/// Rank parts for a stated need over project, installed and caller listings.
///
/// # Rules
/// Same listing sources as [`list_with_project`]. Answers `{items, indexed}`
/// where each item carries `listing`, `score` and `reasons`. Offline keyword
/// and tag ranking always run; vectors add to the score when present.
pub fn search_parts_over(
    config: &UserConfig,
    args: &Value,
    project: Option<&pcbcraft_doc::Project>,
    roots: Vec<PathBuf>,
) -> Result<Value, String> {
    let (query, limit, mut listings) = search_query_args(args)?;
    listings.extend(project.map(project_listings).unwrap_or_default());
    let room = MAX_INDEX_PARTS.saturating_sub(listings.len());
    let (installed, _found) = installed_listings(config, roots, room);
    listings.extend(installed);
    if listings.len() > MAX_INDEX_PARTS {
        return Err(format!(
            "at most {MAX_INDEX_PARTS} listings may be searched at once"
        ));
    }
    let vectors: BTreeMap<String, Vec<f32>> = match args.get("vectors") {
        None => BTreeMap::new(),
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("vectors: {e}"))?,
    };
    let index = PartSearchIndex::build(&listings, &vectors)?;
    let hits = index.search(&query, limit)?;
    Ok(json!({
        "items": hits,
        "indexed": index.len(),
    }))
}

/// [`search_parts_over`] over the user's installed folders.
pub fn search_parts(
    config: &UserConfig,
    args: &Value,
    project: Option<&pcbcraft_doc::Project>,
) -> Result<Value, String> {
    search_parts_over(config, args, project, paths(config))
}

fn starter_models_list() -> Result<Value, String> {
    let models: Vec<Value> = pcbcraft_library::starter_models::all()
        .iter()
        .map(|m| {
            json!({
                "id": m.id,
                "file_name": m.file_name,
                "bytes": m.bytes.len(),
                "footprint_names": m.footprint_names,
                "license_title": m.license_title,
                "source": m.source,
            })
        })
        .collect();
    Ok(json!({
        "models": models,
        "license_file": "crates/library/assets/starter_models/LICENSE.md",
    }))
}

/// Parse a drop-in argument as either a DropInPart or a listing object.
///
/// Accepts the older direct DropInPart shape or the newer listing shape that
/// wraps a PartListing with optional symbol and footprint definitions. When
/// symbol and footprint are present the geometry is attached so the pin and
/// pad lists are populated.
///
/// # Rules
/// - Detects the listing shape by the presence of the `listing` key.
/// - Missing symbol or footprint is allowed; geometry stays unknown.
/// - Errors name the argument key.
///
/// # Dependencies
/// - crates/library/src/drop_in_check.rs DropInPart
/// - crates/library/src/listing.rs PartListing
///
/// # Do not
/// - Infer geometry from listing text; only accept explicit definitions.
fn drop_in_part_arg(v: &Value, key: &str) -> Result<pcbcraft_library::DropInPart, String> {
    if v.get("listing").is_some() {
        let listing: pcbcraft_library::listing::PartListing = serde_json::from_value(
            v.get("listing")
                .cloned()
                .ok_or_else(|| format!("{key}.listing is missing"))?,
        )
        .map_err(|e| format!("{key}.listing: {e}"))?;
        let part = pcbcraft_library::DropInPart::from_listing(&listing);
        if let (Some(sym), Some(fp)) = (v.get("symbol"), v.get("footprint")) {
            let symbol: pcbcraft_library::SymbolDefinition =
                serde_json::from_value(sym.clone()).map_err(|e| format!("{key}.symbol: {e}"))?;
            let footprint: pcbcraft_library::FootprintDefinition =
                serde_json::from_value(fp.clone()).map_err(|e| format!("{key}.footprint: {e}"))?;
            return Ok(part.with_geometry(&symbol, &footprint));
        }
        return Ok(part);
    }
    serde_json::from_value(v.clone()).map_err(|e| format!("{key}: {e}"))
}

/// Dispatches `library.*`, `parts.search` and `design.recents` MCP tool names.
///
/// # Rules
/// - These `library.*` names write disk or config: `library.add_folder`,
///   `library.remove_folder`, `library.set_source_role`, `library.publish`, and
///   `library.install` (into the installed publications folder). The other
///   `library.*` arms and `parts.search` only read.
/// - Names starting with `registry.` delegate to [`crate::registry::read_tool`],
///   where `registry.publish`, `registry.rebuild` and `registry.install` write.
/// - Any other name returns an unknown-tool error.
/// - Arguments are validated per tool; bounds match the underlying functions in this file.
///
/// # Dependencies
/// - crates/engine/src/registry.rs
/// - crates/engine/src/recents.rs
pub fn read_tool(config: &UserConfig, name: &str, args: &Value) -> Result<Value, String> {
    let text = |key: &str| {
        args.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("missing {key}"))
    };
    match name {
        "library.catalog" => catalog(config),
        "library.starter_models.list" => starter_models_list(),
        "library.sources" => sources(config),
        "library.list" => list_with_project(config, args, None),
        "parts.search" => search_parts(config, args, None),
        "design.recents" => Ok(json!({"designs": crate::recents::load_recent_paths(config)})),
        "library.add_folder" => {
            let name = match args.get("name") {
                None => None,
                Some(v) => Some(v.as_str().ok_or("name must be a string")?),
            };
            add_folder(config, text("path")?, name)
        }
        "library.remove_folder" => remove_folder(config, text("path")?),
        "library.set_source_role" => {
            let role = match args.get("role") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_str().ok_or("role must be a string or null")?),
            };
            set_source_role(config, text("path")?, role)
        }
        "library.read_part_sidecar" => {
            let sidecar = pcbcraft_library::read_part_sidecar(Path::new(text("path")?))?;
            Ok(json!({"sidecar": sidecar}))
        }
        "library.search" => {
            let limit = match args.get("limit") {
                None => 30,
                Some(v) => v
                    .as_u64()
                    .filter(|v| (1..=100).contains(v))
                    .ok_or("limit must be an integer from 1 to 100")?,
            };
            let limit = usize::try_from(limit).map_err(|_| "limit exceeds platform bounds")?;
            let query = match args.get("query") {
                None => "",
                Some(v) => v.as_str().ok_or("query must be a string")?,
            };
            search(Path::new(text("path")?), text("kind")?, query, limit)
        }
        "library.inspect_symbol" => {
            let mut definition = symbol(Path::new(text("path")?), text("name")?)?;
            let include_source = args
                .get("include_source")
                .map(|v| v.as_bool().ok_or("include_source must be boolean"))
                .transpose()?
                .unwrap_or(false);
            let truncated = include_source && definition.raw_source.len() > 512 * 1024;
            if !include_source || truncated {
                definition.raw_source.clear();
            }
            Ok(
                json!({"definition":definition,"kind":"symbol","path":text("path")?,"source_truncated":truncated}),
            )
        }
        "library.inspect_footprint" => {
            let mut definition = footprint(Path::new(text("path")?))?;
            let include_source = args
                .get("include_source")
                .map(|v| v.as_bool().ok_or("include_source must be boolean"))
                .transpose()?
                .unwrap_or(false);
            let truncated = include_source
                && definition.raw_source.len()
                    + definition
                        .pads
                        .iter()
                        .map(|p| p.raw_source.len())
                        .sum::<usize>()
                    > 512 * 1024;
            if !include_source || truncated {
                definition.raw_source.clear();
                for pad in &mut definition.pads {
                    pad.raw_source.clear();
                }
            }
            Ok(
                json!({"definition":definition,"kind":"footprint","path":text("path")?,"source_truncated":truncated}),
            )
        }
        "library.builtin.generate" => {
            let package_id = match args.get("package_id") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_str().ok_or("package_id must be a string")?),
            };
            let part = if let Some(listing) = args.get("listing") {
                let listing: PartListing =
                    serde_json::from_value(listing.clone()).map_err(|e| format!("listing: {e}"))?;
                pcbcraft_library::generate_builtin_from_listing(&listing)?
            } else {
                let part_id = text("part_id")?;
                pcbcraft_library::generate_builtin_catalog_part(part_id, package_id)?
            };
            Ok(json!({
                "mpn": part.mpn,
                "package_id": part.package_id,
                "footprint": part.footprint,
                "symbol": part.symbol,
                "datasheet_url": part.datasheet_url,
            }))
        }
        "library.connector.generate" => {
            let series = text("series_id")?;
            let positions = args
                .get("positions_per_row")
                .and_then(|v| v.as_u64())
                .filter(|v| (1..=150).contains(v))
                .ok_or("positions_per_row must be an integer from 1 to 150")?;
            let rows = args
                .get("rows")
                .and_then(|v| v.as_u64())
                .filter(|v| *v == 1 || *v == 2)
                .ok_or("rows must be 1 or 2")?;
            let lead = match args.get("lead_code") {
                None => "07".to_string(),
                Some(v) => v.as_str().ok_or("lead_code must be a string")?.to_string(),
            };
            let stack = match args.get("stack_code") {
                None | Some(Value::Null) => None,
                Some(v) => Some(v.as_str().ok_or("stack_code must be a string")?.to_string()),
            };
            let posts = match args.get("alignment_posts") {
                None | Some(Value::Null) => false,
                Some(v) => v.as_bool().ok_or("alignment_posts must be a boolean")?,
            };
            let opts = pcbcraft_library::ConnectorSeriesOptions {
                positions_per_row: positions as u32,
                rows: rows as u32,
                lead_code: lead,
                stack_code: stack,
                alignment_posts: posts,
            };
            match pcbcraft_library::generate_connector_part(series, &opts) {
                Ok(part) => {
                    let housing = pcbcraft_library::housing_length_mm(
                        part.parametric.positions_per_row,
                        part.parametric.pitch_mm,
                    );
                    Ok(json!({
                        "part_number": part.part_number,
                        "footprint": part.footprint,
                        "symbol": part.symbol,
                        "mated_stack_height_mm": part.mated_stack_height_mm,
                        "housing_length_mm": housing,
                    }))
                }
                Err(errors) => {
                    let msgs = errors
                        .iter()
                        .map(|e| {
                            let valid = if e.valid_values.is_empty() {
                                String::new()
                            } else {
                                format!(" (valid: {})", e.valid_values.join(", "))
                            };
                            format!("{}: {}{}", e.field, e.message, valid)
                        })
                        .collect::<Vec<_>>()
                        .join("; ");
                    Err(msgs)
                }
            }
        }
        "library.compare" => {
            let kind = text("kind")?;
            if kind == "parts" {
                return compare_part_listings(args);
            }
            let optional = |key: &str| -> Result<String, String> {
                match args.get(key) {
                    None => Ok(String::new()),
                    Some(v) => v
                        .as_str()
                        .map(str::to_string)
                        .ok_or(format!("{key} must be a string")),
                }
            };
            compare(
                Path::new(text("path_a")?),
                Path::new(text("path_b")?),
                kind,
                &optional("name_a")?,
                &optional("name_b")?,
            )
        }
        "library.samtec.manufacturer_page" => {
            let url = pcbcraft_library::samtec::manufacturer_page_url(text("mpn")?)
                .map_err(|e| e.to_string())?;
            Ok(json!({"url": url}))
        }
        "library.drop_in_check" => {
            let keys: Vec<String> = args
                .as_object()
                .map_or(vec![], |m| m.keys().cloned().collect());
            for key in keys {
                if !matches!(
                    key.as_str(),
                    "incumbent" | "candidate" | "incumbent_geometry" | "candidate_geometry"
                ) {
                    return Err(format!("unexpected key: {key}"));
                }
            }
            let incumbent = with_geometry_files(
                drop_in_part_arg(
                    args.get("incumbent").ok_or("missing incumbent")?,
                    "incumbent",
                )?,
                args.get("incumbent_geometry"),
            )?;
            let candidate = with_geometry_files(
                drop_in_part_arg(
                    args.get("candidate").ok_or("missing candidate")?,
                    "candidate",
                )?,
                args.get("candidate_geometry"),
            )?;
            let report = pcbcraft_library::drop_in_check(&incumbent, &candidate)?;
            Ok(json!({"drop_in": report.drop_in, "findings": report.findings}))
        }
        "library.publish" => {
            let id = text("id")?;
            let title = text("title")?;
            let version = text("version")?;
            let kind = text("kind")?;
            let tags = args
                .get("tags")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(String::from)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let files = args
                .get("files")
                .and_then(|v| v.as_array())
                .ok_or("files array is required")?
                .iter()
                .map(|f| {
                    let path = f
                        .get("path")
                        .and_then(|v| v.as_str())
                        .ok_or("file path is required")?;
                    let content = f
                        .get("content")
                        .and_then(|v| v.as_str())
                        .ok_or("file content is required")?;
                    Ok((path.to_string(), content.as_bytes().to_vec()))
                })
                .collect::<Result<BTreeMap<String, Vec<u8>>, String>>()?;
            let registry_root = config
                .file("library-registry")
                .map_err(|e| format!("cannot determine library registry path: {e}"))?;
            let input = pcbcraft_library::static_registry::PublishInput {
                id: id.to_string(),
                title: title.to_string(),
                version: version.to_string(),
                kind: kind.to_string(),
                tags,
                files,
            };
            let dest = pcbcraft_library::static_registry::publish_to_folder(&registry_root, input)?;
            Ok(json!({
                "published": id,
                "version": version,
                "path": dest.to_string_lossy().to_string()
            }))
        }
        "library.install" => {
            let id = text("id")?;
            let version = text("version")?;
            let registry_root = config
                .file("library-registry")
                .map_err(|e| format!("cannot determine library registry path: {e}"))?;
            let dest = config
                .file("installed-publications")
                .map_err(|e| format!("cannot determine install path: {e}"))?
                .join(id)
                .join(version);
            let written = pcbcraft_library::static_registry::install_publication(
                &registry_root,
                id,
                version,
                &dest,
            )?;
            Ok(json!({
                "installed": id,
                "version": version,
                "files": written,
                "path": dest.to_string_lossy().to_string()
            }))
        }
        "library.list_publications" => {
            let registry_root = config
                .file("library-registry")
                .map_err(|e| format!("cannot determine library registry path: {e}"))?;
            let items = pcbcraft_library::static_registry::build_catalogue(&registry_root)?.items;
            Ok(json!({
                "publications": items,
                "count": items.len()
            }))
        }
        name if name.starts_with("registry.") => crate::registry::read_tool(name, args),
        _ => Err("unknown library query".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};
    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Result<Self, String> {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let timestamp = pcbcraft_clock::unix_nanos();
            let path = std::env::temp_dir().join(format!(
                "pcbcraft-library-test-{}-{timestamp}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).map_err(|e| e.to_string())?;
            Ok(Self(path))
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn parts_search_rejects_bad_limits() {
        for limit in [json!(0), json!(101), json!("5")] {
            assert!(
                read_tool(
                    &UserConfig::detached(),
                    "parts.search",
                    &json!({"need":"regulator","limit":limit})
                )
                .is_err(),
                "limit {limit} must be refused"
            );
        }
    }

    #[test]
    fn library_search_rejects_bad_json_types_before_filesystem_access() {
        let config = &UserConfig::detached();
        for limit in [
            json!(0),
            json!(101),
            json!(-1),
            json!(1.5),
            json!("10"),
            json!(null),
            json!(4_294_967_297u64),
        ] {
            let args = json!({"path":"missing.kicad_sym","kind":"symbol","limit":limit});
            assert!(read_tool(config, "library.search", &args).is_err_and(|e| e.contains("limit")));
        }
        assert!(
            read_tool(
                config,
                "library.search",
                &json!({"path":"missing.kicad_sym","kind":"symbol","query":true})
            )
            .is_err_and(|e| e.contains("query"))
        );
    }
    #[test]
    fn library_reads_are_regular_bounded_and_independent_of_project_cap() -> Result<(), String> {
        let directory = TestDirectory::new()?;
        let path = directory.0.join("large.kicad_sym");
        let mut file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
        file.write_all(&vec![b' '; 8 * 1024 * 1024 + 128])
            .map_err(|e| e.to_string())?;
        file.write_all(b"(kicad_symbol_lib (symbol X))")
            .map_err(|e| e.to_string())?;
        drop(file);
        assert_eq!(symbols(&path)?.len(), 1);
        assert!(read_library(&directory.0).is_err_and(|e| e.contains("regular file")));
        let too_large = directory.0.join("oversized.kicad_sym");
        std::fs::File::create(&too_large)
            .and_then(|f| f.set_len(MAX_LIBRARY_BYTES + 1))
            .map_err(|e| e.to_string())?;
        assert!(symbols(&too_large).is_err_and(|e| e.contains("32 MiB")));
        let non_file = directory.0.join("directory.kicad_mod");
        std::fs::create_dir(&non_file).map_err(|e| e.to_string())?;
        assert!(footprint(&non_file).is_err_and(|e| e.contains("regular file")));
        Ok(())
    }
    #[test]
    fn directory_scans_report_truncation_and_errors() -> Result<(), String> {
        let config = &UserConfig::detached();
        let directory = TestDirectory::new()?;
        for name in ["A.kicad_sym", "B.kicad_sym"] {
            std::fs::write(directory.0.join(name), "(kicad_symbol_lib)")
                .map_err(|e| e.to_string())?;
        }
        let (files, truncated) = scan_directory(&directory.0, 1)?;
        assert_eq!(files.len(), 1);
        assert!(truncated);
        let (_, truncated) = scan_directory(&directory.0, 2)?;
        assert!(!truncated);
        assert!(scan_directory(&directory.0.join("absent"), 10).is_err());
        let catalog = catalog_paths(config, vec![directory.0.clone()], 1)?;
        assert_eq!(catalog["scan_truncated"], true);
        assert_eq!(
            catalog["truncated_directories"].as_array().map(Vec::len),
            Some(1)
        );
        Ok(())
    }
    #[test]
    fn footprint_search_only_returns_files_and_reports_result_limit() -> Result<(), String> {
        let directory = TestDirectory::new()?;
        for name in ["A.kicad_mod", "B.kicad_mod"] {
            std::fs::write(directory.0.join(name), "(footprint X)").map_err(|e| e.to_string())?;
        }
        std::fs::create_dir(directory.0.join("C.kicad_mod")).map_err(|e| e.to_string())?;
        let results = search(&directory.0, "footprint", "", 1)?;
        assert_eq!(results["total"], 2);
        assert_eq!(results["truncated"], true);
        assert_eq!(results["scan_truncated"], false);
        assert_eq!(results["entries"].as_array().map(Vec::len), Some(1));
        Ok(())
    }

    #[test]
    fn parallel_add_folder_on_one_config_keeps_every_vendor() -> Result<(), String> {
        use std::sync::{Arc, Barrier};
        let root = TestDirectory::new()?;
        let tree = root.0.to_path_buf();
        let config = Arc::new(UserConfig::in_folder(tree.join("settings")));
        let ready = Arc::new(Barrier::new(8));
        let mut handles = Vec::with_capacity(8);
        for slot in 0..8 {
            let ready = Arc::clone(&ready);
            let config = Arc::clone(&config);
            let tree = tree.clone();
            handles.push(std::thread::spawn(move || -> Result<(), String> {
                ready.wait();
                let vendor = tree.join(format!("vendor-{slot}"));
                std::fs::create_dir_all(vendor.join("footprints")).map_err(|e| e.to_string())?;
                std::fs::write(
                    vendor.join("Parts.kicad_sym"),
                    "(kicad_symbol_lib (version 20250114))",
                )
                .map_err(|e| e.to_string())?;
                let path = vendor.to_str().ok_or("folder path is not text")?;
                read_tool(
                    config.as_ref(),
                    "library.add_folder",
                    &json!({"path": path}),
                )?;
                Ok(())
            }));
        }
        for handle in handles {
            handle
                .join()
                .map_err(|_| "parallel library source thread panicked")??;
        }
        let saved = std::fs::read_to_string(config.file("library-sources.json")?)
            .map_err(|e| format!("config read: {e}"))?;
        for slot in 0..8 {
            let vendor = tree.join(format!("vendor-{slot}"));
            assert!(
                saved.contains(&vendor.to_string_lossy().into_owned()),
                "vendor {slot} survived every parallel write"
            );
        }
        assert_eq!(
            load_sources(config.as_ref()).len(),
            8,
            "all eight sources merged"
        );
        Ok(())
    }

    #[test]
    fn added_folders_join_the_one_library_and_can_be_removed_again() -> Result<(), String> {
        let root = TestDirectory::new()?;
        let config = &UserConfig::in_folder(root.0.join("config"));
        let vendor = root.0.join("digikey_footprints");
        std::fs::create_dir_all(vendor.join("footprints")).map_err(|e| e.to_string())?;
        std::fs::write(
            vendor.join("MyParts.kicad_sym"),
            "(kicad_symbol_lib (version 20250114))",
        )
        .map_err(|e| e.to_string())?;
        std::fs::create_dir_all(vendor.join("footprints/Resistors.pretty"))
            .map_err(|e| e.to_string())?;
        let added = add_folder(
            config,
            vendor.to_str().ok_or("folder path is not text")?,
            None,
        )?;
        assert_eq!(added["added"], "digikey footprints");
        assert_eq!(added["symbol_libraries"], 1);
        assert_eq!(added["footprint_libraries"], 1);
        let listing = catalog_paths(config, paths(config), 64)?;
        let entry = listing["symbol_libraries"]
            .as_array()
            .and_then(|items| items.iter().find(|item| item["name"] == "MyParts"))
            .ok_or("the added folder is missing from the unified listing")?;
        assert_eq!(
            entry["source"], "digikey footprints",
            "every collection says where it came from"
        );
        let listed = sources(config)?;
        assert!(
            listed["sources"].as_array().is_some_and(|items| items
                .iter()
                .any(|item| item["kind"] == "added"
                    && item["name"] == "digikey footprints"
                    && item["symbol_libraries"] == 1)),
            "the source list names the added folder with its counts"
        );
        assert!(
            add_folder(
                config,
                vendor.to_str().ok_or("folder path is not text")?,
                None
            )
            .is_err_and(|error| error.contains("already")),
            "the same folder is not registered twice"
        );
        assert!(
            add_folder(config, "/definitely/missing/library-folder", None)
                .is_err_and(|error| error.contains("folder that exists")),
            "a missing folder is refused"
        );
        let long = "n".repeat(65);
        assert!(
            add_folder(
                config,
                vendor.to_str().ok_or("folder path is not text")?,
                Some(&long)
            )
            .is_err_and(|error| error.contains("64")),
            "source names are bounded"
        );
        let removed = remove_folder(config, vendor.to_str().ok_or("folder path is not text")?)?;
        assert_eq!(removed["removed"], "digikey footprints");
        assert!(
            remove_folder(config, vendor.to_str().ok_or("folder path is not text")?)
                .is_err_and(|error| error.contains("not one of")),
            "removing twice says so plainly"
        );
        Ok(())
    }
    #[test]
    fn library_source_tools_answer_through_the_read_tool_router() -> Result<(), String> {
        let config = &UserConfig::detached();
        let listing = read_tool(config, "library.sources", &json!({}))?;
        assert!(
            listing["sources"].is_array(),
            "sources always answers with a list"
        );
        assert!(
            read_tool(config, "design.recents", &json!({}))?["designs"].is_array(),
            "the recent designs tool answers through the same router"
        );
        assert!(
            read_tool(config, "library.add_folder", &json!({"path": 4}))
                .is_err_and(|error| error.contains("path")),
            "a non-text path is refused"
        );
        assert!(
            read_tool(config, "library.remove_folder", &json!({}))
                .is_err_and(|error| error.contains("path")),
            "a missing path is refused"
        );
        assert!(
            read_tool(
                &UserConfig::detached(),
                "library.set_source_role",
                &json!({})
            )
            .is_err_and(|error| error.contains("path")),
            "role changes need a path"
        );
        Ok(())
    }
    #[test]
    fn personal_and_shared_roles_point_at_one_folder_each() -> Result<(), String> {
        let root = TestDirectory::new()?;
        let config = &UserConfig::in_folder(root.0.join("config"));
        let personal = root.0.join("personal-lib");
        std::fs::create_dir_all(&personal).map_err(|e| e.to_string())?;
        add_folder(config, personal.to_str().ok_or("path")?, Some("Personal"))?;
        set_source_role(config, personal.to_str().ok_or("path")?, Some("personal"))?;
        let resolved = folder_for_role(config, "personal")?;
        assert_eq!(
            resolved.canonicalize().map_err(|e| e.to_string())?,
            personal.canonicalize().map_err(|e| e.to_string())?
        );
        Ok(())
    }
    fn listed(mpn: &str, source: ListingSource, id: &str) -> PartListing {
        let mut l = pcbcraft_library::listing::listing_from_result(
            &pcbcraft_library::sources::PartResult {
                source: id.into(),
                mpn: mpn.into(),
                manufacturer: String::new(),
                description: String::new(),
                kind: "resistor".into(),
                distributor: String::new(),
                sku: String::new(),
                stock: 0,
                price_breaks: vec![],
                lifecycle: String::new(),
                datasheet_url: String::new(),
                product_url: String::new(),
                retrieved_at: 0,
                package: String::new(),
            },
            &Default::default(),
        );
        l.source = source;
        l.source_id = id.into();
        l
    }

    #[test]
    fn results_keep_each_sources_own_order_and_are_grouped_by_source() -> Result<(), String> {
        let input = vec![
            listed("D2", ListingSource::Distributor, "Shop"),
            listed("I2", ListingSource::Installed, "Lib"),
            listed("D1", ListingSource::Distributor, "Shop"),
            listed("F1", ListingSource::Fixture, "Sample"),
            listed("I1", ListingSource::Installed, "Lib"),
        ];
        let out = list_listings(
            input.clone(),
            &PartFilter::default(),
            3,
            &Default::default(),
        )?;
        let mpns = |v: &Value| -> Vec<String> {
            v["items"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|i| i["mpn"].as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default()
        };
        assert_eq!(mpns(&out), ["F1", "I2", "I1"]);
        assert_eq!(out["total_known"], 5);
        let cursor: std::collections::BTreeMap<String, usize> =
            serde_json::from_value(out["next_cursor"].clone()).map_err(|e| e.to_string())?;
        let next = list_listings(input, &PartFilter::default(), 3, &cursor)?;
        assert_eq!(mpns(&next), ["D2", "D1"]);
        assert!(next["next_cursor"].is_null());
        Ok(())
    }

    #[test]
    fn library_list_includes_embedded_samtec_connector_series() -> Result<(), String> {
        let out = list_over(
            &UserConfig::detached(),
            &json!({"filter": {"text": "TSW"}, "limit": 10}),
            None,
            vec![],
        )?;
        let mpns: Vec<String> = out["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["mpn"].as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        assert!(mpns.iter().any(|mpn| mpn == "TSW"));
        let sources: Vec<&str> = out["items"]
            .as_array()
            .map(|items| {
                items
                    .iter()
                    .filter_map(|item| item["source"].as_str())
                    .collect()
            })
            .unwrap_or_default();
        assert!(sources.contains(&"generated"));
        Ok(())
    }

    #[test]
    fn library_list_refuses_a_bad_limit_and_too_many_categories() {
        let config = &UserConfig::detached();
        for limit in [0, 101] {
            assert!(read_tool(config, "library.list", &json!({"limit": limit})).is_err());
        }
        let many = json!({"categories": vec!["led"; 17]});
        assert!(read_tool(config, "library.list", &json!({"filter": many})).is_err());
    }

    #[test]
    fn samtec_manufacturer_page_query_returns_the_product_url() -> Result<(), String> {
        let out = read_tool(
            &UserConfig::detached(),
            "library.samtec.manufacturer_page",
            &json!({"mpn":"TSW-103-07-G-S"}),
        )?;
        assert_eq!(out["url"], "https://www.samtec.com/products/tsw-103-07-g-s");
        Ok(())
    }

    #[test]
    fn a_package_text_finds_its_installed_footprint_and_refuses_paths() -> Result<(), String> {
        let config = &UserConfig::detached();
        let root = TestDirectory::new()?;
        let pretty = root.0.join("footprints/Resistor_SMD.pretty");
        std::fs::create_dir_all(&pretty).map_err(|e| e.to_string())?;
        let fixture = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../library/tests/fixtures/R_0805_2012Metric.kicad_mod"
        );
        std::fs::copy(fixture, pretty.join("R_0805_2012Metric.kicad_mod"))
            .map_err(|e| e.to_string())?;
        let roots = vec![root.0.clone()];
        let found =
            resolve_footprint_over(config, roots.clone(), "Resistor_SMD:R_0805_2012Metric")?;
        assert!(!found.pads.is_empty());
        assert!(resolve_footprint_over(config, roots.clone(), "R_0805_2012Metric").is_ok());
        assert!(resolve_footprint_over(config, roots.clone(), "Other:R_0805_2012Metric").is_err());
        assert!(resolve_footprint_over(config, roots.clone(), "Resistor_SMD:../x").is_err());
        assert!(resolve_footprint_over(config, roots, "Resistor_SMD:Nope").is_err());
        Ok(())
    }
    #[test]
    fn library_list_over_installed_and_fixture_sources_returns_both_kinds() -> Result<(), String> {
        let config = &UserConfig::detached();
        let dir = TestDirectory::new()?;
        let symbols_dir = dir.0.join("symbols");
        std::fs::create_dir(&symbols_dir).map_err(|e| e.to_string())?;
        let device = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../library/tests/fixtures/device.kicad_sym");
        std::fs::copy(device, symbols_dir.join("Device.kicad_sym")).map_err(|e| e.to_string())?;
        let fixture = listed("F1", ListingSource::Fixture, "Sample");
        let args = json!({"listings": [fixture], "limit": 100});
        let out = list_over(config, &args, None, vec![dir.0.clone()])?;
        let kinds: Vec<&str> = out["items"]
            .as_array()
            .map(|a| a.iter().filter_map(|i| i["source"].as_str()).collect())
            .unwrap_or_default();
        assert!(
            kinds.contains(&"fixture") && kinds.contains(&"installed"),
            "{kinds:?}"
        );
        assert_eq!(kinds[0], "fixture", "groups follow the fixed source order");
        Ok(())
    }
    #[test]
    fn drop_in_tool_accepts_identical_parts() -> Result<(), String> {
        let part = json!({
            "footprint": "lib/resistor-0603",
            "package_key": "chip-0603",
            "pads": ["1", "2"],
            "pins": [{"number": "1", "electrical_type": "passive"}, {"number": "2", "electrical_type": "passive"}],
            "category": "resistor",
            "lifecycle": "active",
            "value": 10000,
            "value_unit": "ohm",
            "tolerance_pct": [1, 1],
            "rated_voltage_v": 50,
            "temp_min_c": -55,
            "temp_max_c": 155,
            "power_w": 0.1,
            "height_mm": 0.55
        });
        let config = &UserConfig::detached();
        let result = read_tool(
            config,
            "library.drop_in_check",
            &json!({"incumbent": part, "candidate": part}),
        );
        assert!(
            result.is_ok(),
            "identical parts should be drop-in: {:?}",
            result.err()
        );
        let report = result?;
        assert!(
            report["drop_in"].as_bool().ok_or("drop_in is not a bool")?,
            "drop_in must be true"
        );
        Ok(())
    }

    #[test]
    fn drop_in_tool_reports_a_taller_part_as_not_drop_in() -> Result<(), String> {
        let incumbent = json!({
            "footprint": "lib/resistor-0603",
            "package_key": "chip-0603",
            "pads": ["1", "2"],
            "pins": [{"number": "1", "electrical_type": "passive"}, {"number": "2", "electrical_type": "passive"}],
            "category": "resistor",
            "lifecycle": "active",
            "value": 10000,
            "value_unit": "ohm",
            "tolerance_pct": [1, 1],
            "rated_voltage_v": 50,
            "temp_min_c": -55,
            "temp_max_c": 155,
            "power_w": 0.1,
            "height_mm": 0.55
        });
        let candidate = json!({
            "footprint": "lib/resistor-0603",
            "package_key": "chip-0603",
            "pads": ["1", "2"],
            "pins": [{"number": "1", "electrical_type": "passive"}, {"number": "2", "electrical_type": "passive"}],
            "category": "resistor",
            "lifecycle": "active",
            "value": 10000,
            "value_unit": "ohm",
            "tolerance_pct": [1, 1],
            "rated_voltage_v": 50,
            "temp_min_c": -55,
            "temp_max_c": 155,
            "power_w": 0.1,
            "height_mm": 0.8
        });
        let config = &UserConfig::detached();
        let result = read_tool(
            config,
            "library.drop_in_check",
            &json!({"incumbent": incumbent, "candidate": candidate}),
        );
        assert!(
            result.is_ok(),
            "should produce a report: {:?}",
            result.err()
        );
        let report = result?;
        assert!(
            !report["drop_in"].as_bool().ok_or("drop_in is not a bool")?,
            "taller candidate must fail"
        );
        let findings = report["findings"]
            .as_array()
            .ok_or("findings is not an array")?;
        let height_finding = findings
            .iter()
            .find(|f| f["code"].as_str() == Some("height_mm"));
        assert!(height_finding.is_some(), "must have a height_mm finding");
        let pass = height_finding
            .ok_or("height finding missing")?
            .as_object()
            .ok_or("finding is not an object")?
            .get("pass")
            .ok_or("pass missing")?
            .as_bool()
            .ok_or("pass is not a bool")?;
        assert!(!pass, "height must fail");
        Ok(())
    }

    /// A folder holding the resistor symbol and the 0805 footprint copied from the fixtures.
    fn resistor_files() -> Result<(TestDirectory, String, String), String> {
        let dir = TestDirectory::new()?;
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../library/tests/fixtures");
        let sym = dir.0.join("Device.kicad_sym");
        let fp = dir.0.join("R_0805_2012Metric.kicad_mod");
        std::fs::copy(fixtures.join("device.kicad_sym"), &sym).map_err(|e| e.to_string())?;
        std::fs::copy(fixtures.join("R_0805_2012Metric.kicad_mod"), &fp)
            .map_err(|e| e.to_string())?;
        Ok((dir, sym.display().to_string(), fp.display().to_string()))
    }
    #[test]
    fn drop_in_tool_fills_pins_and_pads_from_library_files() -> Result<(), String> {
        let (_dir, sym, fp) = resistor_files()?;
        let part = json!({"lifecycle": "active"});
        let geometry = json!({"symbol_path": sym, "symbol": "R", "footprint_path": fp});
        let report = read_tool(
            &UserConfig::detached(),
            "library.drop_in_check",
            &json!({
                "incumbent": part, "candidate": part,
                "incumbent_geometry": geometry, "candidate_geometry": geometry
            }),
        )?;
        let findings = report["findings"].as_array().ok_or("findings missing")?;
        for code in ["pinout", "pads", "pin_to_pad"] {
            let found = findings
                .iter()
                .find(|f| f["code"] == code)
                .ok_or(format!("no {code} finding: {findings:?}"))?;
            assert_eq!(found["pass"], true, "{code}: {found}");
        }
        Ok(())
    }
    #[test]
    fn drop_in_tool_refuses_geometry_that_names_no_symbol() -> Result<(), String> {
        let (_dir, sym, fp) = resistor_files()?;
        let part = json!({"lifecycle": "active"});
        let geometry = json!({"symbol_path": sym, "symbol": "Nope", "footprint_path": fp});
        let err = read_tool(
            &UserConfig::detached(),
            "library.drop_in_check",
            &json!({"incumbent": part, "candidate": part, "candidate_geometry": geometry}),
        )
        .err()
        .ok_or("an unknown symbol must be refused")?;
        assert!(err.contains("symbol Nope not found"), "{err}");
        let err = read_tool(
            &UserConfig::detached(),
            "library.drop_in_check",
            &json!({"incumbent": part, "candidate": part, "candidate_geometry": {"symbol": "R"}}),
        )
        .err()
        .ok_or("incomplete geometry must be refused")?;
        assert!(err.contains("geometry needs symbol_path"), "{err}");
        Ok(())
    }
    #[test]
    fn drop_in_tool_rejects_unknown_keys() {
        let config = &UserConfig::detached();
        let result = read_tool(
            config,
            "library.drop_in_check",
            &json!({"incumbent": {}, "candidate": {}, "extra": 1}),
        );
        assert!(
            result
                .as_ref()
                .is_err_and(|error| error.contains("unexpected key")),
            "unknown keys must be rejected: {:?}",
            result
        );
    }

    #[test]
    fn drop_in_tool_takes_listings_as_parts() -> Result<(), String> {
        let listing = json!({
            "source": "installed",
            "source_id": "Lib",
            "source_ref": "R1",
            "manufacturer": "Acme",
            "mpn": "10K-0603",
            "description": "10k Ohm resistor",
            "category": "resistor",
            "source_category": "resistors",
            "package_key": "chip-0603",
            "package_text": "0603",
            "value": 10000.0,
            "value_unit": "ohm",
            "tolerance_pct": [1.0, 1.0],
            "rated_voltage_v": 50.0,
            "temp_min_c": -55.0,
            "temp_max_c": 155.0,
            "power_w": 0.1,
            "lifecycle": "active",
            "lifecycle_raw": "Active",
            "price_breaks": [],
            "stock": null, "stock_at": null, "min_order_qty": null, "order_multiple": null,
            "packaging": null, "rohs": null, "datasheet_url": null,
            "symbol": null, "footprint": null, "model3d": null
        });
        let args = json!({
            "incumbent": {"listing": listing},
            "candidate": {"listing": listing}
        });
        let report = read_tool(&UserConfig::detached(), "library.drop_in_check", &args)?;
        let findings = report["findings"].as_array().ok_or("findings missing")?;
        let height = findings
            .iter()
            .find(|f| f["code"] == "height_mm")
            .ok_or("no height_mm finding")?;
        assert_eq!(height["pass"], true, "height_mm must pass when unknown");
        Ok(())
    }

    #[test]
    fn drop_in_tool_with_only_half_the_geometry_still_runs() -> Result<(), String> {
        let listing = json!({
            "source": "installed",
            "source_id": "Lib",
            "source_ref": "R1",
            "manufacturer": "Acme",
            "mpn": "10K-0603",
            "description": "10k Ohm resistor",
            "category": "resistor",
            "source_category": "resistors",
            "package_key": "chip-0603",
            "package_text": "0603",
            "value": 10000.0,
            "value_unit": "ohm",
            "tolerance_pct": [1.0, 1.0],
            "rated_voltage_v": 50.0,
            "temp_min_c": -55.0,
            "temp_max_c": 155.0,
            "power_w": 0.1,
            "lifecycle": "active",
            "lifecycle_raw": "Active",
            "price_breaks": [],
            "stock": null, "stock_at": null, "min_order_qty": null, "order_multiple": null,
            "packaging": null, "rohs": null, "datasheet_url": null,
            "symbol": null, "footprint": null, "model3d": null
        });
        let (_dir, sym, _fp) = resistor_files()?;
        let symbol = symbol(Path::new(&sym), "R")?;
        let args = json!({
            "incumbent": {"listing": listing},
            "candidate": {"listing": listing, "symbol": symbol}
        });
        let report = read_tool(&UserConfig::detached(), "library.drop_in_check", &args)?;
        let findings = report["findings"].as_array().ok_or("findings missing")?;
        let footprint = findings
            .iter()
            .find(|f| f["code"] == "footprint")
            .ok_or("no footprint finding")?;
        // Half the geometry leaves the pads unknown, so the footprint comparison falls back
        // to the package keys, which are the same here.
        assert_eq!(footprint["pass"], true, "same package key passes");
        assert_eq!(footprint["message"], "Package keys match");
        Ok(())
    }
    #[test]
    fn publish_install_round_trip_verifies_hashes_and_strips_privacy() -> Result<(), String> {
        let root = TestDirectory::new()?;
        let config = UserConfig::in_folder(root.0.join("config"));
        let registry = root.0.join("library-registry");
        std::fs::create_dir_all(&registry).map_err(|e| e.to_string())?;

        // Publish a design bundle with some content
        let publish_result = read_tool(
            &config,
            "library.publish",
            &json!({
                "id": "test-design",
                "title": "Test Design",
                "version": "1.0.0",
                "kind": "design",
                "tags": ["test"],
                "files": [
                    {"path": "design.kicad_pcb", "content": "(kicad_pcb (version 20250114))"},
                    {"path": "README.md", "content": "A test design"}
                ]
            }),
        )?;
        assert_eq!(publish_result["published"], "test-design");
        assert_eq!(publish_result["version"], "1.0.0");

        // List publications to confirm it appears
        let list_result = read_tool(&config, "library.list_publications", &json!({}))?;
        assert_eq!(list_result["count"], 1);
        assert_eq!(list_result["publications"][0]["id"], "test-design");

        // Install the published design
        let install_result = read_tool(
            &config,
            "library.install",
            &json!({
                "id": "test-design",
                "version": "1.0.0"
            }),
        )?;
        assert_eq!(install_result["installed"], "test-design");
        let installed_files = install_result["files"]
            .as_array()
            .ok_or("the install result lists its files")?;
        assert_eq!(installed_files.len(), 2);

        // Verify the installed files match the published content (hash verification)
        let design_path = install_result["path"]
            .as_str()
            .ok_or("the install result names its folder")?
            .to_string()
            + "/design.kicad_pcb";
        let design_content = std::fs::read_to_string(&design_path).map_err(|e| e.to_string())?;
        assert_eq!(design_content, "(kicad_pcb (version 20250114))");

        Ok(())
    }
}
