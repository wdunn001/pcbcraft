//! The Celestial library as an online source: about 7,900 symbols and 2,200 footprints with
//! 3D models, read from its maker's public repository one file at a time.
//!
//! # Rules
//! - Nothing of the library ships with PCBCraft. A search reads the list of file names; a file
//!   is fetched when its card is shown or placed, and kept in the user's cache.
//! - The maker's part table (orderable numbers, parameters, prices and the footprint of each
//!   part) sits behind an account and is not read. A symbol gets a footprint only when the
//!   symbol file names one or one footprint has the same name, and only when every pin has a pad.
//! - Each file is checked against the content id in the list before it is used.
//! - Terms: free to use in any design, not to be sold, credit to the source. Every notice says so.
//!
//! # Dependencies
//! - crates/library/src/open_library.rs (`Fetcher`, card types)
//! - crates/library/src/cad.rs
//! - crates/library/src/cad_cache.rs
//! - crates/library/src/schlib.rs (reads symbols)
//! - crates/library/src/pcblib.rs (reads footprints)
//!
//! # Do not
//! - Match a symbol to a footprint by package words; that is a guess the person has to make.
use crate::cad::{CadFile, CadKind, CadRef, CadSource, LicenseInfo, MAX_FILE_BYTES, Provenance};
use crate::cad_cache::CadCache;
use crate::online_import::read_footprint_file;
use crate::open_library::{
    CardScope, FOOTPRINT_SKU_PREFIX, FetchError, Fetcher, LISTING_TTL_SECS, pct, squash,
};
use crate::pcblib::{PcbLibOptions, read_pcblib};
use crate::sources::{Attribution, MAX_RESULTS, PartResult, SourceError, check_query};
use crate::{FootprintDefinition, SymbolDefinition};
use serde::{Deserialize, Serialize};
use sha1::{Digest, Sha1};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

/// Id used in cache keys and notices.
pub const SOURCE_ID: &str = "celestial-library";
/// Name shown on cards.
pub const SOURCE_NAME: &str = "Celestial library";
const API: &str = "https://api.github.com/repos/issus/altium-library/git";
const FILES: &str = "https://raw.githubusercontent.com/issus/altium-library";
const PAGE: &str = "https://github.com/issus/altium-library";
const BRANCH: &str = "master";
const TERMS_NAME: &str = "Celestial library terms";
const TERMS_URL: &str = "https://github.com/issus/altium-library#readme";
/// Most files one half of the library may list.
const MAX_FILES: usize = 100_000;

/// What the library's own mechanical layers are for. The newer files state this; the older
/// ones use the same layers without saying so.
const MECHANICAL: &[(u32, &str)] = &[
    (13, "F.Fab"),
    (14, "B.Fab"),
    (15, "F.CrtYd"),
    (16, "B.CrtYd"),
];

#[derive(Deserialize)]
struct RefAnswer {
    object: RefObject,
}
#[derive(Deserialize)]
struct RefObject {
    sha: String,
}
#[derive(Deserialize)]
struct TreeAnswer {
    tree: Vec<TreeItem>,
    #[serde(default)]
    truncated: bool,
}
#[derive(Deserialize)]
struct TreeItem {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}

/// One file of the library.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Item {
    /// Folder below `symbols` or `footprints`.
    folder: String,
    /// File name with its ending.
    file: String,
    /// Content id of the file.
    id: String,
}

impl Item {
    /// The part's own name: the file name without its ending and the words that repeat the folder.
    fn name(&self) -> &str {
        const JOIN: &str = " - ";
        let stem = self.file.rsplit_once('.').map_or(&*self.file, |(s, _)| s);
        let Some((_, rest)) = stem.split_once(JOIN).filter(|(kind, _)| {
            kind.eq_ignore_ascii_case("SCH") || kind.eq_ignore_ascii_case("PCB")
        }) else {
            return stem;
        };
        let after_folder = rest
            .get(..self.folder.len())
            .filter(|head| head.eq_ignore_ascii_case(&self.folder))
            .and_then(|_| rest.get(self.folder.len()..))
            .and_then(|tail| tail.strip_prefix(JOIN));
        match after_folder {
            Some(name) => name,
            None => rest.split_once(JOIN).map_or(rest, |(_, name)| name),
        }
    }
}

/// The file list of one half of the library at one revision.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct Index {
    commit: String,
    items: Vec<Item>,
}

/// The folder and file ending of one half. A 3D model sits inside its footprint file.
fn folder(kind: CadKind) -> (&'static str, &'static str) {
    match kind {
        CadKind::Symbol => ("symbols", ".schlib"),
        CadKind::Footprint | CadKind::Model => ("footprints", ".pcblib"),
    }
}

fn from_fetch(err: FetchError, what: &str) -> SourceError {
    match err {
        FetchError::Offline(m) => SourceError::Unavailable(format!(
            "no connection to the {SOURCE_NAME}, and {what} is not saved on this computer yet ({m})"
        )),
        FetchError::NotFound => SourceError::NotFound(what.to_owned()),
        FetchError::RateLimited { retry_after_secs } => {
            SourceError::RateLimited { retry_after_secs }
        }
        FetchError::Failed(m) => {
            SourceError::Unavailable(format!("the {SOURCE_NAME} could not be read: {m}"))
        }
        FetchError::Pending => {
            SourceError::Unavailable(format!("the {SOURCE_NAME} is still answering"))
        }
    }
}

/// The content id the repository gives a file: a hash over its length and bytes.
fn content_id(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", bytes.len()).as_bytes());
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn is_content_id(id: &str) -> bool {
    id.len() == 40 && id.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// The Celestial library as a CAD source.
///
/// # Rules
/// - Contract: crates/library/src/cad.rs (`CadSource`).
/// - The first search of a day costs at most four small requests; later ones cost none.
///
/// # Dependencies
/// - crates/library/src/cad_cache.rs
///
/// # Do not
/// - Create one before the person has switched the source on.
pub struct CelestialSource {
    fetcher: Box<dyn Fetcher>,
    cache: CadCache,
    clock: Box<dyn Fn() -> u64 + Send + Sync>,
    /// Lists already read in this session: symbols, footprints.
    lists: Mutex<[Option<Arc<Index>>; 2]>,
}

impl CelestialSource {
    /// A source over a transport and a cache.
    pub fn new(fetcher: Box<dyn Fetcher>, cache: CadCache) -> Self {
        Self {
            fetcher,
            cache,
            clock: Box::new(crate::wall_clock::unix_secs_now),
            lists: Mutex::new([None, None]),
        }
    }

    /// Replace the clock (seconds since the Unix epoch), for tests.
    pub fn with_clock(mut self, clock: Box<dyn Fn() -> u64 + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    /// Forget the file lists and every cached file, so the next use asks the library again.
    pub fn clear(&self) -> Result<(), SourceError> {
        if let Ok(mut lists) = self.lists.lock() {
            *lists = [None, None];
        }
        self.cache.purge()
    }

    fn ask<T: for<'de> Deserialize<'de>>(&self, url: &str) -> Result<T, SourceError> {
        let bytes = self
            .fetcher
            .get(url)
            .map_err(|e| from_fetch(e, "the file list"))?;
        serde_json::from_slice(&bytes).map_err(|_| {
            SourceError::Unavailable(format!("the {SOURCE_NAME} answered in an unknown form"))
        })
    }

    fn tree(&self, id: &str, whole: bool) -> Result<Vec<TreeItem>, SourceError> {
        if !is_content_id(id) {
            return Err(SourceError::Invalid(
                "the library list names an unusable revision".into(),
            ));
        }
        let tail = if whole { "?recursive=1" } else { "" };
        let answer: TreeAnswer = self.ask(&format!("{API}/trees/{id}{tail}"))?;
        if answer.truncated || answer.tree.len() > MAX_FILES {
            return Err(SourceError::Invalid(
                "the library list is too long to read".into(),
            ));
        }
        Ok(answer.tree)
    }

    /// Read the list again. An unchanged revision costs one request and keeps the saved list.
    fn read_index(&self, kind: CadKind, saved: Option<&Index>) -> Result<Index, SourceError> {
        let (top, ending) = folder(kind);
        let head: RefAnswer = self.ask(&format!("{API}/ref/heads/{BRANCH}"))?;
        let commit = head.object.sha;
        if let Some(same) = saved.filter(|s| s.commit == commit) {
            return Ok(same.clone());
        }
        let half = self
            .tree(&commit, false)?
            .into_iter()
            .find(|i| i.kind == "tree" && i.path == top)
            .ok_or_else(|| SourceError::NotFound(top.to_owned()))?;
        let items = self
            .tree(&half.sha, true)?
            .into_iter()
            .filter(|i| i.kind == "blob" && i.path.to_ascii_lowercase().ends_with(ending))
            .filter(|i| is_content_id(&i.sha))
            .filter_map(|i| {
                // Deeper folders hold the maker's own backups.
                let (folder, file) = i.path.split_once('/').filter(|(_, f)| !f.contains('/'))?;
                Some(Item {
                    folder: folder.to_owned(),
                    file: file.to_owned(),
                    id: i.sha,
                })
            })
            .collect();
        Ok(Index { commit, items })
    }

    /// The file list of one half: kept for the session, else saved, else asked. A failed ask
    /// falls back to a saved list of any age.
    fn index(&self, kind: CadKind) -> Result<Arc<Index>, SourceError> {
        let (top, _) = folder(kind);
        let slot = usize::from(kind != CadKind::Symbol);
        if let Ok(lists) = self.lists.lock()
            && let Some(Some(list)) = lists.get(slot)
        {
            return Ok(list.clone());
        }
        let key = format!("{top}.json");
        let now = (self.clock)();
        let saved = self.cache.get_listing(SOURCE_ID, &key)?.and_then(|s| {
            serde_json::from_str::<Index>(&s.body)
                .ok()
                .map(|list| (s.stored_at, list))
        });
        let list = match saved {
            Some((at, list)) if now.saturating_sub(at) < LISTING_TTL_SECS => list,
            saved => match self.read_index(kind, saved.as_ref().map(|(_, list)| list)) {
                Ok(list) => {
                    if let Ok(text) = serde_json::to_string(&list) {
                        // A failed save must not hide a list that was read fine.
                        let _ = self.cache.put_listing(SOURCE_ID, &key, &text, now);
                    }
                    list
                }
                // Not kept for the session, so the next search asks again.
                Err(e) => return saved.map(|(_, list)| Arc::new(list)).ok_or(e),
            },
        };
        let list = Arc::new(list);
        if let Ok(mut lists) = self.lists.lock()
            && let Some(place) = lists.get_mut(slot)
        {
            *place = Some(list.clone());
        }
        Ok(list)
    }

    /// Entries that hold every word of the query, best match first.
    fn search_refs(&self, kind: CadKind, query: &str) -> Result<Vec<CadRef>, SourceError> {
        let words: Vec<String> = check_query(query)?
            .split_whitespace()
            .map(squash)
            .filter(|w| !w.is_empty())
            .collect();
        if words.is_empty() {
            return Ok(Vec::new());
        }
        let joined = words.concat();
        let index = self.index(kind)?;
        let mut hits: Vec<(u8, &Item)> = index
            .items
            .iter()
            .filter_map(|item| {
                let name = squash(item.name());
                let place = squash(&item.folder);
                if !words
                    .iter()
                    .all(|w| name.contains(w.as_str()) || place.contains(w.as_str()))
                {
                    return None;
                }
                let rank = if name == joined {
                    0
                } else if name.starts_with(&joined) {
                    1
                } else if name.contains(&joined) {
                    2
                } else {
                    3
                };
                Some((rank, item))
            })
            .collect();
        hits.sort_by(|a, b| {
            (a.0, a.1.name().len(), a.1.name()).cmp(&(b.0, b.1.name().len(), b.1.name()))
        });
        Ok(hits
            .into_iter()
            .filter_map(|(_, i)| {
                CadRef::new(kind, &i.folder, i.name())
                    .and_then(|r| r.with_revision(&i.id))
                    .ok()
            })
            .take(MAX_RESULTS)
            .collect())
    }

    fn locate(&self, r: &CadRef) -> Result<(Item, Arc<Index>), SourceError> {
        r.check()?;
        let index = self.index(r.kind)?;
        let item = index
            .items
            .iter()
            .find(|i| i.folder == r.library && i.name() == r.name)
            .cloned()
            .ok_or_else(|| SourceError::NotFound(format!("{} {}", r.library, r.name)))?;
        Ok((item, index))
    }

    /// Cards for a search, symbols and/or footprints, in the form the parts list shows.
    ///
    /// # Rules
    /// - The sku is `Library/Name`, or `footprint:Library/Name` for a footprint.
    /// - With both kinds asked for, one kind failing leaves the other's cards.
    pub fn search_cards(
        &self,
        scope: CardScope,
        query: &str,
    ) -> Result<Vec<PartResult>, SourceError> {
        let kinds: &[CadKind] = match scope {
            CardScope::Symbols => &[CadKind::Symbol],
            CardScope::Footprints => &[CadKind::Footprint],
            CardScope::Both => &[CadKind::Symbol, CadKind::Footprint],
        };
        let mut out = Vec::new();
        let mut failure = None;
        for kind in kinds {
            match self.search_refs(*kind, query) {
                Ok(refs) => out.extend(refs.iter().map(|r| self.card(r))),
                Err(e) => failure = failure.or(Some(e)),
            }
        }
        match (out.is_empty(), failure) {
            (true, Some(e)) => Err(e),
            _ => Ok(out),
        }
    }

    fn card(&self, r: &CadRef) -> PartResult {
        let (what, prefix) = match r.kind {
            CadKind::Footprint => ("Footprint", FOOTPRINT_SKU_PREFIX),
            _ => ("Symbol", ""),
        };
        PartResult {
            source: SOURCE_NAME.into(),
            mpn: r.name.clone(),
            manufacturer: String::new(),
            description: format!("{what} in {}. {TERMS_NAME}.", r.library),
            kind: String::new(),
            distributor: String::new(),
            sku: format!("{prefix}{}/{}", r.library, r.name),
            stock: 0,
            price_breaks: Vec::new(),
            lifecycle: String::new(),
            datasheet_url: String::new(),
            product_url: PAGE.into(),
            retrieved_at: (self.clock)(),
            package: String::new(),
        }
    }

    /// The STEP model inside a footprint file, kept beside it in the cache.
    fn fetch_step(&self, model: &CadRef) -> Result<CadFile, SourceError> {
        let (item, _) = self.locate(model)?;
        let from = CadRef::new(CadKind::Footprint, &item.folder, item.name())?;
        let mut file = self.fetch(&from)?;
        let options = PcbLibOptions {
            mechanical: MECHANICAL,
            models: true,
        };
        let step = read_pcblib(&file.bytes, &options)
            .map_err(|e| SourceError::Invalid(e.to_string()))?
            .into_iter()
            .find_map(|f| f.step)
            .ok_or_else(|| SourceError::NotFound(format!("a 3D model for {}", item.name())))?;
        if step.len() > MAX_FILE_BYTES {
            return Err(SourceError::Invalid("the 3D model is too large".into()));
        }
        // A failed save must not hide a model that was read fine.
        let _ = self
            .cache
            .put(SOURCE_ID, &model_path(&item), Some(&item.id), &step);
        file.bytes = step;
        file.cad_ref =
            CadRef::new(CadKind::Model, &item.folder, item.name())?.with_revision(&item.id)?;
        file.provenance.kind = CadKind::Model;
        Ok(file)
    }

    /// The one footprint called `name`, whatever folder it is in.
    fn footprint_named(&self, name: &str) -> Result<Option<CadRef>, SourceError> {
        let wanted = squash(name);
        if wanted.is_empty() {
            return Ok(None);
        }
        let Some(index) = if_answered(self.index(CadKind::Footprint))? else {
            return Ok(None);
        };
        let mut same = index.items.iter().filter(|i| squash(i.name()) == wanted);
        let (Some(item), None) = (same.next(), same.next()) else {
            return Ok(None);
        };
        Ok(CadRef::new(CadKind::Footprint, &item.folder, item.name()).ok())
    }
}

/// `None` for a file that is missing or unusable, and an error when the library did not answer,
/// so that asking again may help.
fn if_answered<T>(read: Result<T, SourceError>) -> Result<Option<T>, SourceError> {
    match read {
        Ok(found) => Ok(Some(found)),
        Err(e @ (SourceError::Unavailable(_) | SourceError::RateLimited { .. })) => Err(e),
        Err(SourceError::NotFound(_) | SourceError::Invalid(_)) => Ok(None),
    }
}

/// Where the model of a footprint file is kept in the cache.
fn model_path(item: &Item) -> String {
    format!("models/{}/{}.step", item.folder, item.name())
}

/// Whether every pin of the symbol has a pad of the same number.
fn pins_have_pads(symbol: &SymbolDefinition, footprint: &FootprintDefinition) -> bool {
    let pads: BTreeSet<&str> = footprint.pads.iter().map(|p| p.number.as_str()).collect();
    !symbol.pins.is_empty() && symbol.pins.iter().all(|p| pads.contains(p.number.as_str()))
}

/// Contract: crates/library/src/cad.rs
impl CadSource for CelestialSource {
    fn id(&self) -> &str {
        SOURCE_ID
    }
    fn name(&self) -> &str {
        SOURCE_NAME
    }
    fn license(&self) -> LicenseInfo {
        LicenseInfo {
            name: TERMS_NAME.into(),
            url: TERMS_URL.into(),
            terms_note: "Free to use in any design, commercial ones too. The files may not be \
                sold, and the source must be credited."
                .into(),
        }
    }
    fn attribution(&self) -> Attribution {
        Attribution {
            text: "Library data: the Celestial library by Mark Harris".into(),
            url: PAGE.into(),
        }
    }
    fn list_libraries(&self, kind: CadKind) -> Result<Vec<String>, SourceError> {
        if kind == CadKind::Model {
            return Ok(Vec::new());
        }
        let names: BTreeSet<String> = self
            .index(kind)?
            .items
            .iter()
            .map(|i| i.folder.clone())
            .collect();
        Ok(names.into_iter().collect())
    }
    fn list_entries(&self, kind: CadKind, library: &str) -> Result<Vec<CadRef>, SourceError> {
        CadRef::new(kind, library, "x")?;
        if kind == CadKind::Model {
            return Ok(Vec::new());
        }
        let index = self.index(kind)?;
        let mut out: Vec<CadRef> = index
            .items
            .iter()
            .filter(|i| i.folder == library)
            .filter_map(|i| {
                CadRef::new(kind, library, i.name())
                    .and_then(|r| r.with_revision(&i.id))
                    .ok()
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(out)
    }
    fn search(&self, kind: CadKind, query: &str) -> Result<Vec<CadRef>, SourceError> {
        if kind == CadKind::Model {
            return Ok(Vec::new());
        }
        self.search_refs(kind, query)
    }
    fn cached_path(&self, cad_ref: &CadRef) -> Option<std::path::PathBuf> {
        let (item, _) = self.locate(cad_ref).ok()?;
        let path = match cad_ref.kind {
            CadKind::Model => model_path(&item),
            kind => format!("{}/{}/{}", folder(kind).0, item.folder, item.file),
        };
        self.cache.file_path(SOURCE_ID, &path, &item.id)
    }
    fn fetch(&self, cad_ref: &CadRef) -> Result<CadFile, SourceError> {
        if cad_ref.kind == CadKind::Model {
            return self.fetch_step(cad_ref);
        }
        let (item, index) = self.locate(cad_ref)?;
        let (top, _) = folder(cad_ref.kind);
        let path = format!("{top}/{}/{}", item.folder, item.file);
        let bytes = match self.cache.get(SOURCE_ID, &path, Some(&item.id))? {
            Some(b) => b,
            None => {
                let pieces: Vec<String> = path.split('/').map(pct).collect();
                let url = format!("{FILES}/{}/{}", index.commit, pieces.join("/"));
                let b = self.fetcher.get(&url).map_err(|e| from_fetch(e, &path))?;
                if b.len() > MAX_FILE_BYTES {
                    return Err(SourceError::Invalid("the file is too large".into()));
                }
                if content_id(&b) != item.id {
                    return Err(SourceError::Invalid(format!(
                        "{path} does not match the library's own list"
                    )));
                }
                // A failed save must not hide a file that was fetched fine.
                let _ = self.cache.put(SOURCE_ID, &path, Some(&item.id), &b);
                b
            }
        };
        let resolved =
            CadRef::new(cad_ref.kind, &item.folder, item.name())?.with_revision(&item.id)?;
        let terms = self.license();
        Ok(CadFile {
            provenance: Provenance {
                source_id: SOURCE_ID.into(),
                source_name: SOURCE_NAME.into(),
                kind: cad_ref.kind,
                upstream_path: path,
                blob_id: item.id,
                commit_id: index.commit.clone(),
                license_name: terms.name,
                license_url: terms.url,
                attribution: self.attribution().text,
            },
            cad_ref: resolved,
            bytes,
        })
    }
    fn mechanical_layers(&self) -> &'static [(u32, &'static str)] {
        MECHANICAL
    }
    fn footprint_of(&self, symbol: &SymbolDefinition) -> Result<Option<CadRef>, SourceError> {
        let named = match self.footprint_named(&symbol.footprint)? {
            Some(named) => Some(named),
            None => self.footprint_named(&symbol.name)?,
        };
        let Some(found) = named else {
            return Ok(None);
        };
        let Some(file) = if_answered(self.fetch(&found))? else {
            return Ok(None);
        };
        let fits = read_footprint_file(self, &file).is_ok_and(|f| pins_have_pads(symbol, &f));
        Ok(fits.then_some(found))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_drop_the_words_that_repeat_the_folder() {
        let name = |folder: &str, file: &str| {
            Item {
                folder: folder.into(),
                file: file.into(),
                id: String::new(),
            }
            .name()
            .to_owned()
        };
        assert_eq!(
            name("RF - Module", "SCH - RF - MODULE - Maker MOD-32.SchLib"),
            "Maker MOD-32"
        );
        assert_eq!(
            name(
                "Capacitor - MLCC",
                "PCB - CAPACITOR - MLCC - CAP 1206 - 0.8MM.PCBLIB"
            ),
            "CAP 1206 - 0.8MM"
        );
        assert_eq!(
            name("Amps", "PCB - RF AMPLIFIER - Maker A1.PcbLib"),
            "Maker A1"
        );
        assert_eq!(name("Leadless", "Maker 96-Ball.PcbLib"), "Maker 96-Ball");
    }

    #[test]
    fn content_ids_match_the_repository_rule() {
        assert_eq!(content_id(b""), "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391");
    }
}
