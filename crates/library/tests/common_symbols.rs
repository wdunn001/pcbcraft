//! Oracle tests for the embedded common symbol pack under `library/common/`.
use pcbcraft_library::common::{
    COMMON_SYMBOL_SET, COMMON_SYMBOLS_COMMIT, COMMON_SYMBOLS_TAG, MAX_COMMON_DIRECTORY_BYTES,
    common_symbols_source, parse_manifest,
};
use pcbcraft_library::static_registry::sha256_hex;
use std::path::{Path, PathBuf};

const COMMON_ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../library/common");

fn common_root() -> PathBuf {
    PathBuf::from(COMMON_ROOT)
}

fn pin_numbers(def: &pcbcraft_library::SymbolDefinition) -> Vec<String> {
    def.pins.iter().map(|p| p.number.clone()).collect()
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
    let cases: &[(&str, &str, &[&str])] = &[
        ("Transistor_BJT", "MMBT3904", &["1", "2", "3"]),
        ("Transistor_FET", "2N7002", &["1", "2", "3"]),
        (
            "Amplifier_Operational",
            "LM358",
            &["1", "2", "3", "5", "6", "7", "4", "8"],
        ),
        ("Timer", "NE555D", &["1", "8", "2", "3", "4", "5", "6", "7"]),
    ];
    for (library, name, oracle) in cases {
        let (def, _) = source
            .load_symbol(library, name)
            .map_err(|e| format!("{library} {name}: {e}"))?;
        let got = pin_numbers(&def);
        let want: Vec<String> = oracle.iter().map(|s| (*s).to_string()).collect();
        if got != want {
            return Err(format!(
                "{library} {name} pin numbers {:?}, expected {:?}",
                got, want
            ));
        }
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
