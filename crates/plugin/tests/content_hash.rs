use pcbcraft_plugin::{parse_manifest, referenced_files_content_hash};
use std::fs;
use std::path::{Path, PathBuf};

fn example_plugin_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/example-pin-map")
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let ty = entry.file_type().map_err(|e| e.to_string())?;
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_all(&from, &to)?;
        } else {
            fs::copy(&from, &to).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[test]
fn manifest_without_content_hash_skips_oversized_referenced_file_reads() -> Result<(), String> {
    const OVER_HASH_BUDGET: usize = 8_388_609;

    let scratch = std::env::temp_dir().join("pcbcraft-plugin-no-hash-read-test");
    if scratch.exists() {
        fs::remove_dir_all(&scratch).map_err(|e| e.to_string())?;
    }
    copy_dir_all(&example_plugin_root(), &scratch)?;
    let template_path = scratch.join("templates/pin-map.tsv.toml");
    fs::write(&template_path, vec![b'x'; OVER_HASH_BUDGET]).map_err(|e| e.to_string())?;
    let bytes = fs::read(scratch.join("plugin.toml")).map_err(|e| e.to_string())?;
    parse_manifest(&scratch, &bytes)?;
    Ok(())
}

#[test]
fn correct_content_hash_lets_the_plugin_load() -> Result<(), String> {
    let root = example_plugin_root();
    let manifest_path = root.join("plugin.toml");
    let bytes = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let hash = referenced_files_content_hash(&root, &bytes)?;
    let text = std::str::from_utf8(&bytes).map_err(|_| "manifest not utf-8")?;
    let with_hash = text.replace(
        "license = \"GPL-3.0-or-later\"\n\n",
        &format!("license = \"GPL-3.0-or-later\"\ncontent_hash = \"{hash}\"\n\n"),
    );
    parse_manifest(&root, with_hash.as_bytes())?;
    Ok(())
}

#[test]
fn changed_template_file_rejects_content_hash() -> Result<(), String> {
    let scratch = std::env::temp_dir().join("pcbcraft-plugin-content-hash-test");
    if scratch.exists() {
        fs::remove_dir_all(&scratch).map_err(|e| e.to_string())?;
    }
    copy_dir_all(&example_plugin_root(), &scratch)?;
    let manifest_path = scratch.join("plugin.toml");
    let template_path = scratch.join("templates/pin-map.tsv.toml");
    let original_manifest = fs::read(&manifest_path).map_err(|e| e.to_string())?;
    let hash = referenced_files_content_hash(&scratch, &original_manifest)?;
    let text = std::str::from_utf8(&original_manifest).map_err(|_| "manifest not utf-8")?;
    let with_hash = text.replace(
        "license = \"GPL-3.0-or-later\"\n\n",
        &format!("license = \"GPL-3.0-or-later\"\ncontent_hash = \"{hash}\"\n\n"),
    );
    fs::write(&template_path, b"# tampered\n").map_err(|e| e.to_string())?;
    match parse_manifest(&scratch, with_hash.as_bytes()) {
        Err(msg) if msg == "content_hash does not match the referenced plugin files" => {}
        Ok(_) => return Err("expected content_hash mismatch".into()),
        Err(other) => return Err(format!("unexpected error: {other}")),
    }
    Ok(())
}
