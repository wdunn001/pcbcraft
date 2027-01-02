//! The Celestial library source over a written listing and the licensed test files in
//! tests/fixtures/binary_library/. No file of the library itself is stored here.
mod common;

use common::Boxed;
use pcbcraft_library::cad::{
    CadKind, CadRef, CadSource, CadSourceContractProbe, check_cad_source_contract_with_probe,
};
use pcbcraft_library::cad_cache::CadCache;
use pcbcraft_library::celestial::{CelestialSource, SOURCE_NAME};
use pcbcraft_library::online_import::{pin_every_pad, read_footprint_file};
use pcbcraft_library::open_import::import_open;
use pcbcraft_library::open_library::{CardScope, FetchError, Fetcher};
use pcbcraft_library::pcblib::{PcbLibOptions, read_pcblib};
use pcbcraft_library::symbol_inherit::read_symbol_with_parents;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

const API: &str = "https://api.github.com/repos/issus/altium-library/git";
const FILES: &str = "https://raw.githubusercontent.com/issus/altium-library";
const COMMIT: &str = "1111111111111111111111111111111111111111";
const SYMBOLS: &str = "2222222222222222222222222222222222222222";
const FOOTPRINTS: &str = "3333333333333333333333333333333333333333";

/// A stand-in for the repository: answers by address and remembers what was asked.
#[derive(Clone, Default)]
struct Repo {
    answers: Arc<Mutex<BTreeMap<String, Vec<u8>>>>,
    asked: Arc<Mutex<Vec<String>>>,
    offline: Arc<AtomicBool>,
}

impl Fetcher for Repo {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        if self.offline.load(Ordering::SeqCst) {
            return Err(FetchError::Offline("test is offline".into()));
        }
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(url.to_owned());
        }
        self.answers
            .lock()
            .ok()
            .and_then(|a| a.get(url).cloned())
            .ok_or(FetchError::NotFound)
    }
}

fn id_of(bytes: &[u8]) -> String {
    let mut h = Sha1::new();
    h.update(format!("blob {}\0", bytes.len()));
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

impl Repo {
    fn new() -> Result<Self, Boxed> {
        let repo = Self::default();
        repo.set(&format!("{API}/ref/heads/master"), head(COMMIT));
        repo.set(
            &format!("{API}/trees/{COMMIT}"),
            format!(
                r#"{{"tree":[{{"path":"README.md","type":"blob","sha":"{COMMIT}"}},
                {{"path":"symbols","type":"tree","sha":"{SYMBOLS}"}},
                {{"path":"footprints","type":"tree","sha":"{FOOTPRINTS}"}}],"truncated":false}}"#
            ),
        );
        repo.list(
            "symbols",
            SYMBOLS,
            &[
                ("Logic/SCH - LOGIC - MAKER IC-16.SchLib", "IC_16PIN.SchLib"),
                (
                    "Logic/SCH - LOGIC - MAKER IC-13.SCHLIB",
                    "PIN_PROPS_TEST.SchLib",
                ),
            ],
        )?;
        repo.list(
            "footprints",
            FOOTPRINTS,
            &[
                (
                    "Leaded - SOIC/PCB - LEADED - SOIC - MAKER IC16.PcbLib",
                    "MULTIPIN_SOIC.PcbLib",
                ),
                (
                    "Leaded - SOIC/PCB - LEADED - SOIC - MAKER IC-13.PCBLIB",
                    "PAD_TH_SLOT.PcbLib",
                ),
                (
                    "Module/PCB - MODULE - MAKER BLOCK.PcbLib",
                    "BODY_3D_STEP.PcbLib",
                ),
                (
                    "Module/Old/PCB - MODULE - MAKER BLOCK.PcbLib",
                    "BODY_3D_STEP.PcbLib",
                ),
            ],
        )?;
        Ok(repo)
    }
    fn set(&self, url: &str, body: impl Into<Vec<u8>>) {
        if let Ok(mut a) = self.answers.lock() {
            a.insert(url.to_owned(), body.into());
        }
    }
    fn list(&self, top: &str, tree: &str, files: &[(&str, &str)]) -> Result<(), Boxed> {
        let mut rows = vec![r#"{"path":"Logic","type":"tree","sha":"x"}"#.to_owned()];
        for (path, fixture) in files {
            let bytes = std::fs::read(format!(
                "{}/tests/fixtures/binary_library/{fixture}",
                env!("CARGO_MANIFEST_DIR")
            ))?;
            rows.push(format!(
                r#"{{"path":"{path}","type":"blob","sha":"{}"}}"#,
                id_of(&bytes)
            ));
            let address = path.replace(' ', "%20");
            self.set(&format!("{FILES}/{COMMIT}/{top}/{address}"), bytes);
        }
        self.set(
            &format!("{API}/trees/{tree}?recursive=1"),
            format!(r#"{{"tree":[{}],"truncated":false}}"#, rows.join(",")),
        );
        Ok(())
    }
    fn asked(&self) -> Vec<String> {
        self.asked.lock().map(|a| a.clone()).unwrap_or_default()
    }
}

fn head(commit: &str) -> String {
    format!(r#"{{"object":{{"sha":"{commit}","type":"commit"}}}}"#)
}

fn source(repo: &Repo, cache: CadCache, now: &Arc<AtomicU64>) -> CelestialSource {
    let now = now.clone();
    CelestialSource::new(Box::new(repo.clone()), cache)
        .with_clock(Box::new(move || now.load(Ordering::SeqCst)))
}

fn fresh() -> Result<(Repo, CelestialSource), Boxed> {
    let repo = Repo::new()?;
    let s = source(
        &repo,
        CadCache::in_memory(),
        &Arc::new(AtomicU64::new(1_000)),
    );
    Ok((repo, s))
}

#[test]
fn the_source_keeps_the_contract_every_source_keeps() -> Result<(), Boxed> {
    let (_, s) = fresh()?;
    let probe = CadSourceContractProbe {
        kind: CadKind::Symbol,
        library: "Logic".into(),
    };
    check_cad_source_contract_with_probe(&s, Some(&probe)).map_err(|e| e.to_string())?;
    Ok(())
}

#[test]
fn a_search_reads_the_list_once_and_no_file() -> Result<(), Boxed> {
    let (repo, s) = fresh()?;
    let cards = s.search_cards(CardScope::Both, "ic16")?;
    let skus: Vec<&str> = cards.iter().map(|c| c.sku.as_str()).collect();
    assert_eq!(
        skus,
        ["Logic/MAKER IC-16", "footprint:Leaded - SOIC/MAKER IC16"]
    );
    assert!(cards.iter().all(|c| c.source == SOURCE_NAME));
    let asked = repo.asked();
    assert!(asked.iter().all(|u| u.starts_with(API)), "{asked:?}");
    // Words may stand in any order, and match the folder too.
    assert_eq!(s.search_cards(CardScope::Symbols, "logic maker")?.len(), 2);
    assert!(s.search_cards(CardScope::Both, "nothing here")?.is_empty());
    assert_eq!(repo.asked().len(), asked.len());
    // The maker's own backup folder is not offered.
    assert_eq!(s.search_cards(CardScope::Footprints, "block")?.len(), 1);
    Ok(())
}

#[test]
fn a_symbol_brings_the_footprint_of_the_same_name() -> Result<(), Boxed> {
    let (_, s) = fresh()?;
    let params = import_open(&s, "Logic/MAKER IC-16", false)?;
    assert_eq!(params["symbol"]["name"], "MAKER IC-16");
    assert_eq!(params["symbol"]["footprint"], "MAKER IC16");
    assert_eq!(params["footprint"]["name"], "MAKER IC16");
    let notices = params["notices"].to_string();
    assert!(notices.contains(SOURCE_NAME), "{notices}");
    assert!(notices.contains("Celestial library terms"), "{notices}");
    assert!(notices.contains(COMMIT), "{notices}");
    Ok(())
}

#[test]
fn a_footprint_that_lacks_a_pin_is_not_joined() -> Result<(), Boxed> {
    let (_, s) = fresh()?;
    // The names agree, but the footprint has one pad and the symbol thirteen pins.
    let params = import_open(&s, "Logic/MAKER IC-13", false)?;
    assert_eq!(params["symbol"]["name"], "MAKER IC-13");
    assert!(params.get("footprint").is_none(), "{params}");
    Ok(())
}

#[test]
fn a_lost_connection_is_not_taken_for_a_part_without_a_footprint() -> Result<(), Boxed> {
    let (repo, s) = fresh()?;
    s.fetch(&CadRef::new(CadKind::Symbol, "Logic", "MAKER IC-16")?)?;
    // First the footprint list is out of reach, then only the footprint file.
    for list_is_read in [false, true] {
        if list_is_read {
            s.search_cards(CardScope::Footprints, "ic16")?;
        }
        repo.offline.store(true, Ordering::SeqCst);
        let err = import_open(&s, "Logic/MAKER IC-16", false)
            .err()
            .ok_or("the part came without its footprint and nothing said so")?
            .to_string();
        assert!(err.contains("no connection"), "{err}");
        repo.offline.store(false, Ordering::SeqCst);
    }
    let params = import_open(&s, "Logic/MAKER IC-16", false)?;
    assert_eq!(params["footprint"]["name"], "MAKER IC16");
    Ok(())
}

#[test]
fn a_3d_model_is_unpacked_into_the_cache() -> Result<(), Boxed> {
    let dir = tempfile::tempdir()?;
    let repo = Repo::new()?;
    let now = Arc::new(AtomicU64::new(1_000));
    let s = source(&repo, CadCache::open(dir.path()), &now);
    let model = CadRef::new(CadKind::Model, "Module", "MAKER BLOCK")?;
    assert_eq!(s.cached_path(&model), None);
    let file = s.fetch_model(&model)?;
    assert!(file.bytes.starts_with(b"ISO-10303-21"));
    let path = s.cached_path(&model).ok_or("not kept")?;
    assert!(path.starts_with(dir.path()), "{}", path.display());
    assert_eq!(std::fs::read(&path)?, file.bytes);
    // A footprint file without a model says so.
    let none = CadRef::new(CadKind::Model, "Leaded - SOIC", "MAKER IC16")?;
    assert!(s.fetch_model(&none).is_err());
    Ok(())
}

#[test]
fn a_footprint_whose_3d_model_is_damaged_is_still_read() -> Result<(), Boxed> {
    // Streams in the file start on 64 byte steps, and a packed one starts with this byte.
    const STREAM_STEP: usize = 64;
    const PACKED: u8 = 0x78;
    let (_, s) = fresh()?;
    let mut file = s.fetch(&CadRef::new(CadKind::Footprint, "Module", "MAKER BLOCK")?)?;
    let with_model = PcbLibOptions {
        mechanical: &[],
        models: true,
    };
    let damaged = (0..file.bytes.len())
        .step_by(STREAM_STEP)
        .filter(|at| file.bytes[*at] == PACKED)
        .map(|at| {
            let mut copy = file.bytes.clone();
            copy[at] = 0;
            copy
        })
        .find(|copy| {
            read_pcblib(copy, &with_model).is_err()
                && read_pcblib(copy, &PcbLibOptions::default()).is_ok()
        })
        .ok_or("the test file has no packed 3D model to damage")?;
    let whole = read_footprint_file(&s, &file)?;
    file.bytes = damaged;
    assert_eq!(
        read_footprint_file(&s, &file)?,
        whole,
        "the footprint is the same with and without a usable model"
    );
    Ok(())
}

#[test]
fn an_unchanged_library_costs_one_request_the_next_day() -> Result<(), Boxed> {
    let dir = tempfile::tempdir()?;
    let repo = Repo::new()?;
    let now = Arc::new(AtomicU64::new(1_000));
    let first = source(&repo, CadCache::open(dir.path()), &now);
    first.search_cards(CardScope::Symbols, "maker")?;
    let before = repo.asked().len();
    let same_day = source(&repo, CadCache::open(dir.path()), &now);
    same_day.search_cards(CardScope::Symbols, "maker")?;
    assert_eq!(repo.asked().len(), before);
    now.store(200_000, Ordering::SeqCst);
    let next_day = source(&repo, CadCache::open(dir.path()), &now);
    next_day.search_cards(CardScope::Symbols, "maker")?;
    assert_eq!(repo.asked().len(), before + 1);
    // With no connection the saved list still answers, whatever its age.
    now.store(900_000, Ordering::SeqCst);
    repo.offline.store(true, Ordering::SeqCst);
    let offline = source(&repo, CadCache::open(dir.path()), &now);
    assert_eq!(offline.search_cards(CardScope::Symbols, "maker")?.len(), 2);
    Ok(())
}

#[test]
fn a_cleared_library_asks_for_its_list_and_files_again() -> Result<(), Boxed> {
    let (repo, s) = fresh()?;
    let wanted = CadRef::new(CadKind::Symbol, "Logic", "MAKER IC-16")?;
    s.fetch(&wanted)?;
    let first = repo.asked();
    s.fetch(&wanted)?;
    assert_eq!(repo.asked().len(), first.len(), "the kept file is used");
    s.clear()?;
    s.fetch(&wanted)?;
    let again = repo.asked().split_off(first.len());
    assert_eq!(again, first, "the list and the file are asked for again");
    Ok(())
}

#[test]
fn a_file_that_does_not_match_the_list_is_refused() -> Result<(), Boxed> {
    let (repo, s) = fresh()?;
    let url = format!("{FILES}/{COMMIT}/symbols/Logic/SCH%20-%20LOGIC%20-%20MAKER%20IC-16.SchLib");
    repo.set(&url, b"something else".to_vec());
    let wanted = CadRef::new(CadKind::Symbol, "Logic", "MAKER IC-16")?;
    let err = s.fetch(&wanted).err().ok_or("it was accepted")?.to_string();
    assert!(err.contains("does not match"), "{err}");
    Ok(())
}

#[test]
fn pads_the_symbol_leaves_out_get_plain_pins() -> Result<(), Boxed> {
    let (_, s) = fresh()?;
    let read = |kind, library: &str, name: &str| s.fetch(&CadRef::new(kind, library, name)?);
    let file = read(CadKind::Footprint, "Leaded - SOIC", "MAKER IC16")?;
    let footprint = read_footprint_file(&s, &file)?;
    let wanted = CadRef::new(CadKind::Symbol, "Logic", "MAKER IC-16")?;
    let (mut symbol, _) = read_symbol_with_parents(&s, &wanted)?;
    pin_every_pad(&mut symbol, &footprint)?;
    assert_eq!(symbol.pins.len(), 16, "nothing to add");
    symbol.pins.retain(|p| p.number != "7");
    pin_every_pad(&mut symbol, &footprint)?;
    let added = symbol.pins.last().ok_or("no pins")?;
    assert_eq!((added.number.as_str(), added.name.as_str()), ("7", "7"));
    assert_eq!(added.electrical_type, "unspecified");
    assert!(symbol.description.contains("plain pins: 7."));
    symbol.validate()?;
    Ok(())
}
