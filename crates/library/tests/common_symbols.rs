//! Oracle tests for the embedded common symbol pack under `library/common/`.
use pcbcraft_library::cad::{CadKind, CadRef, CadSource};
use pcbcraft_library::common::{
    COMMON_SYMBOL_SET, COMMON_SYMBOLS_COMMIT, COMMON_SYMBOLS_TAG, MAX_COMMON_DIRECTORY_BYTES,
    common_symbols_source, embedded_symbol_manifest_rows, parse_manifest,
};
use pcbcraft_library::static_registry::sha256_hex;
use std::path::{Path, PathBuf};

const COMMON_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/common");

const MMBT3904_PIN_ORACLE: &[(&str, &str)] = &[("1", "B"), ("2", "E"), ("3", "C")];

type PinOracle<'a> = &'a [(&'a str, &'a str)];
type SymbolPinCase<'a> = (&'a str, &'a str, PinOracle<'a>);

fn common_root() -> PathBuf {
    PathBuf::from(COMMON_ROOT)
}

fn reject_duplicate_symbol_paths(paths: &[&str], list_name: &str) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for path in paths {
        if !seen.insert(*path) {
            return Err(format!("duplicate symbol path {path} in {list_name}"));
        }
    }
    Ok(())
}

fn assert_symbol_manifest_and_embed_tables_match(
    manifest_rows: &[(&str, &str)],
    embed_rows: &[(&str, &str)],
) -> Result<(), String> {
    let manifest_paths: Vec<&str> = manifest_rows.iter().map(|(path, _)| *path).collect();
    reject_duplicate_symbol_paths(&manifest_paths, "manifest")?;
    let embed_paths: Vec<&str> = embed_rows.iter().map(|(path, _)| *path).collect();
    reject_duplicate_symbol_paths(&embed_paths, "embedded table")?;
    let from_manifest: std::collections::BTreeMap<String, String> = manifest_rows
        .iter()
        .map(|(path, sha)| ((*path).to_string(), (*sha).to_string()))
        .collect();
    let from_embed: std::collections::BTreeMap<String, String> = embed_rows
        .iter()
        .map(|(path, sha)| ((*path).to_string(), (*sha).to_string()))
        .collect();
    if from_manifest == from_embed {
        return Ok(());
    }
    for (path, sha) in &from_embed {
        match from_manifest.get(path) {
            None => return Err(format!("manifest.toml has no symbol row for {path}")),
            Some(want) if want != sha => {
                return Err(format!(
                    "hash mismatch for {path}: embed table has {sha}, manifest has {want}"
                ));
            }
            _ => {}
        }
    }
    for path in from_manifest.keys() {
        if !from_embed.contains_key(path) {
            return Err(format!(
                "common.rs embed table has no row for manifest path {path}"
            ));
        }
    }
    Ok(())
}

fn pin_number_and_names(def: &pcbcraft_library::SymbolDefinition) -> Vec<(String, String)> {
    def.pins
        .iter()
        .map(|p| (p.number.clone(), p.name.clone()))
        .collect()
}

fn assert_pin_oracle(
    library: &str,
    name: &str,
    def: &pcbcraft_library::SymbolDefinition,
    oracle: &[(&str, &str)],
) -> Result<(), String> {
    let got = pin_number_and_names(def);
    let want: Vec<(String, String)> = oracle
        .iter()
        .map(|(number, pin_name)| ((*number).to_string(), (*pin_name).to_string()))
        .collect();
    if got != want {
        return Err(format!(
            "{library} {name} pin number and name pairs {:?}, expected {:?}",
            got, want
        ));
    }
    Ok(())
}

#[test]
fn a_fetched_symbol_carries_its_file_revision() -> Result<(), String> {
    let source = common_symbols_source();
    let cad_ref = CadRef::new(CadKind::Symbol, "Device", "R").map_err(|e| e.to_string())?;
    let file = source.fetch(&cad_ref).map_err(|e| e.to_string())?;
    if file.cad_ref.revision.is_empty() {
        return Err("fetched common symbol has no revision".into());
    }
    Ok(())
}

#[test]
fn every_common_symbol_loads() -> Result<(), String> {
    let source = common_symbols_source();
    let mut unsupported = Vec::new();
    for (library, name) in COMMON_SYMBOL_SET {
        let (def, _provenance) = source
            .load_symbol(library, name)
            .map_err(|e| format!("{library} {name} failed to load: {e}"))?;
        if def.pins.is_empty() {
            return Err(format!("{library} {name} loaded with no pins"));
        }
        if !def.unsupported.is_empty() {
            unsupported.push(format!("{library} {name}: {}", def.unsupported.join(", ")));
        }
    }
    if !unsupported.is_empty() {
        return Err(format!(
            "these symbols report unsupported features: {}",
            unsupported.join("; ")
        ));
    }
    Ok(())
}

#[test]
fn embedded_symbol_paths_and_hashes_match_the_manifest() -> Result<(), String> {
    let manifest = parse_manifest().map_err(|e| e.to_string())?;
    let manifest_symbol_rows: Vec<(&str, &str)> = manifest
        .files
        .iter()
        .filter(|row| row.path.starts_with("symbols/"))
        .map(|row| (row.path.as_str(), row.sha256.as_str()))
        .collect();
    assert_symbol_manifest_and_embed_tables_match(
        &manifest_symbol_rows,
        &embedded_symbol_manifest_rows(),
    )
}

#[test]
fn duplicate_embedded_symbol_path_is_rejected_with_list_name() -> Result<(), String> {
    let path = "symbols/Device.kicad_symdir/R.kicad_sym";
    let hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let manifest_rows = [(path, hash)];
    let embed_rows = [(path, hash), (path, hash)];
    let err = assert_symbol_manifest_and_embed_tables_match(&manifest_rows, &embed_rows)
        .err()
        .ok_or_else(|| "expected duplicate embedded path to fail".to_string())?;
    if !err.contains(path) || !err.contains("embedded table") {
        return Err(format!("unexpected error text: {err}"));
    }
    Ok(())
}

#[test]
fn duplicate_manifest_symbol_path_is_rejected_with_list_name() -> Result<(), String> {
    let path = "symbols/Device.kicad_symdir/C.kicad_sym";
    let hash = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let manifest_rows = [(path, hash), (path, hash)];
    let embed_rows = [(path, hash)];
    let err = assert_symbol_manifest_and_embed_tables_match(&manifest_rows, &embed_rows)
        .err()
        .ok_or_else(|| "expected duplicate manifest path to fail".to_string())?;
    if !err.contains(path) || !err.contains("manifest") {
        return Err(format!("unexpected error text: {err}"));
    }
    Ok(())
}

#[test]
fn duplicate_failure_message_names_path_and_source_list() -> Result<(), String> {
    let path = "symbols/Timer.kicad_symdir/NE555D.kicad_sym";
    for list_name in ["embedded table", "manifest"] {
        let err = reject_duplicate_symbol_paths(&[path, path], list_name)
            .err()
            .ok_or_else(|| format!("expected duplicate in {list_name} to fail"))?;
        if !err.contains(path) {
            return Err(format!("error missing path in {list_name}: {err}"));
        }
        if !err.contains(list_name) {
            return Err(format!("error missing list name {list_name}: {err}"));
        }
    }
    Ok(())
}

#[test]
fn every_file_matches_its_manifest_hash_and_none_is_unlisted() -> Result<(), String> {
    let manifest = parse_manifest().map_err(|e| e.to_string())?;
    assert_eq!(manifest.tag, COMMON_SYMBOLS_TAG);
    assert_eq!(manifest.commit, COMMON_SYMBOLS_COMMIT);
    let root = common_root();
    let mut listed: std::collections::BTreeSet<String> =
        manifest.files.iter().map(|f| f.path.clone()).collect();
    let mut seen = std::collections::BTreeSet::new();
    walk_files(&root, &root, &mut |rel| {
        if rel == "manifest.toml" {
            return Ok(());
        }
        seen.insert(rel.to_string());
        if !listed.remove(rel) {
            return Err(format!("unlisted file under library/common/: {rel}"));
        }
        let bytes = std::fs::read(root.join(rel)).map_err(|e| e.to_string())?;
        let digest = sha256_hex(&bytes);
        let expected = manifest
            .files
            .iter()
            .find(|f| f.path == rel)
            .map(|f| f.sha256.as_str())
            .ok_or_else(|| format!("manifest missing row for {rel}"))?;
        if digest != expected {
            return Err(format!(
                "digest mismatch for {rel}: got {digest}, want {expected}"
            ));
        }
        Ok(())
    })?;
    if !listed.is_empty() {
        return Err(format!(
            "manifest lists files that are not on disk: {}",
            listed.into_iter().collect::<Vec<_>>().join(", ")
        ));
    }
    if seen.is_empty() {
        return Err("library/common has no files".into());
    }
    Ok(())
}

fn walk_files(
    root: &Path,
    dir: &Path,
    visit: &mut dyn FnMut(&str) -> Result<(), String>,
) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            walk_files(root, &path, visit)?;
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .map_err(|e| e.to_string())?
            .to_string_lossy()
            .replace('\\', "/");
        visit(&rel)?;
    }
    Ok(())
}

#[test]
fn transistor_opamp_and_timer_pins_match_the_source() -> Result<(), String> {
    let source = common_symbols_source();
    let cases: &[SymbolPinCase<'_>] = &[
        ("Transistor_BJT", "MMBT3904", MMBT3904_PIN_ORACLE),
        (
            "Transistor_FET",
            "2N7002",
            &[("1", "G"), ("2", "S"), ("3", "D")],
        ),
        (
            "Amplifier_Operational",
            "LM358",
            &[
                ("1", ""),
                ("2", "-"),
                ("3", "+"),
                ("5", "+"),
                ("6", "-"),
                ("7", ""),
                ("4", "V-"),
                ("8", "V+"),
            ],
        ),
        (
            "Timer",
            "NE555D",
            &[
                ("1", "GND"),
                ("8", "VCC"),
                ("2", "TRIG"),
                ("3", "OUT"),
                ("4", "~{RST}"),
                ("5", "CONT"),
                ("6", "THRES"),
                ("7", "DISCH"),
            ],
        ),
    ];
    for (library, name, oracle) in cases {
        let (def, _) = source
            .load_symbol(library, name)
            .map_err(|e| format!("{library} {name}: {e}"))?;
        assert_pin_oracle(library, name, &def, oracle)?;
    }
    Ok(())
}

#[test]
fn swapping_two_pin_names_on_a_listed_symbol_fails_the_oracle() -> Result<(), String> {
    let source = common_symbols_source();
    let (mut def, _) = source
        .load_symbol("Transistor_BJT", "MMBT3904")
        .map_err(|e| e.to_string())?;
    if def.pins.len() < 2 {
        return Err("MMBT3904 needs at least two pins for this check".into());
    }
    let first = def.pins[0].name.clone();
    def.pins[0].name = def.pins[1].name.clone();
    def.pins[1].name = first;
    if assert_pin_oracle("Transistor_BJT", "MMBT3904", &def, MMBT3904_PIN_ORACLE).is_ok() {
        return Err("swapped pin names should not match the oracle".into());
    }
    Ok(())
}

#[test]
fn the_common_library_stays_under_512_kb() -> Result<(), String> {
    let root = common_root();
    let mut total: u64 = 0;
    walk_files(&root, &root, &mut |rel| {
        let meta = std::fs::metadata(root.join(rel)).map_err(|e| e.to_string())?;
        total = total.saturating_add(meta.len());
        if total as usize > MAX_COMMON_DIRECTORY_BYTES {
            return Err(format!(
                "library/common exceeds {} bytes (currently {total})",
                MAX_COMMON_DIRECTORY_BYTES
            ));
        }
        Ok(())
    })?;
    Ok(())
}
