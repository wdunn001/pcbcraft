//! Acceptance checks for the research datasheet harvest (#114).
//!
//! # Dependencies
//! - research/sources/library/manifest.tsv
//! - research/sources/library/parts/
//! - research/sources/library/gaps.toml
//!
//! # Do not
//! - Download manufacturer PDFs inside tests.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[test]
fn the_harvest_lists_every_stored_pdf_in_the_manifest() -> Result<(), String> {
    let summary = verify_research_library_harvest(&repo_root())?;
    if summary.stored_pdfs < 35 {
        return Err(format!(
            "expected about forty stored datasheets, counted {}",
            summary.stored_pdfs
        ));
    }
    Ok(())
}

#[test]
fn each_part_toml_points_at_its_pdf_with_page_citations() -> Result<(), String> {
    let summary = verify_research_library_harvest(&repo_root())?;
    if summary.part_tomls != summary.stored_pdfs {
        return Err(format!(
            "part TOMLs ({}) must match stored PDFs ({})",
            summary.part_tomls, summary.stored_pdfs
        ));
    }
    Ok(())
}

#[test]
fn gaps_record_parts_the_harvest_could_not_download() -> Result<(), String> {
    let summary = verify_research_library_harvest(&repo_root())?;
    if summary.gaps == 0 {
        return Err("expected a non-empty gaps list for blocked manufacturer hosts".into());
    }
    Ok(())
}

struct ResearchHarvestSummary {
    stored_pdfs: usize,
    part_tomls: usize,
    gaps: usize,
}

fn verify_research_library_harvest(root: &Path) -> Result<ResearchHarvestSummary, String> {
    let lib = root.join("research/sources/library");
    let manifest_path = lib.join("manifest.tsv");
    let manifest_text = std::fs::read_to_string(&manifest_path)
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    let rows = parse_manifest(&manifest_text)?;
    if rows.len() < 35 {
        return Err(format!(
            "expected at least 35 stored datasheets, found {}",
            rows.len()
        ));
    }
    let mut paths = HashSet::new();
    for row in &rows {
        if row.topic != "library" {
            return Err(format!(
                "manifest row for {} must have topic library",
                row.path
            ));
        }
        if row.kind != "datasheet" {
            return Err(format!(
                "manifest row for {} must have kind datasheet",
                row.path
            ));
        }
        if row.stored != "true" {
            return Err(format!(
                "manifest row for {} must set stored true",
                row.path
            ));
        }
        if !row.used_for.contains("harvest") {
            return Err(format!(
                "manifest row for {} must cite the harvest in used_for",
                row.path
            ));
        }
        if row.license.trim().is_empty() {
            return Err(format!("manifest row for {} must set license", row.path));
        }
        if !paths.insert(row.path.clone()) {
            return Err(format!("duplicate manifest path {}", row.path));
        }
        let pdf = root.join(&row.path);
        if !pdf.is_file() {
            return Err(format!("stored PDF missing at {}", row.path));
        }
        let mut head = [0u8; 4];
        let mut file = std::fs::File::open(&pdf).map_err(|e| format!("{}: {e}", pdf.display()))?;
        file.read_exact(&mut head)
            .map_err(|e| format!("{}: {e}", pdf.display()))?;
        if &head != b"%PDF" {
            return Err(format!("{} does not start with %PDF", row.path));
        }
        if row.url.starts_with("http://") {
            return Err(format!(
                "manifest url for {} must be https, not plain http",
                row.path
            ));
        }
        if !row.url.starts_with("https://") {
            return Err(format!(
                "manifest url for {} must be an https manufacturer link",
                row.path
            ));
        }
    }
    let pdf_count = count_pdfs(&lib.join("datasheets"))?;
    if pdf_count != rows.len() {
        return Err(format!(
            "manifest lists {} PDFs but datasheets/ holds {pdf_count}",
            rows.len()
        ));
    }
    let parts_dir = lib.join("parts");
    let part_files = list_tomls(&parts_dir)?;
    if part_files.len() != rows.len() {
        return Err(format!(
            "expected one part TOML per stored PDF ({}), found {}",
            rows.len(),
            part_files.len()
        ));
    }
    let path_to_row: HashMap<String, &ManifestRow> =
        rows.iter().map(|r| (r.path.clone(), r)).collect();
    for part_path in &part_files {
        let text = std::fs::read_to_string(part_path)
            .map_err(|e| format!("{}: {e}", part_path.display()))?;
        let value: toml::Value =
            toml::from_str(&text).map_err(|e| format!("{}: {e}", part_path.display()))?;
        let part = value
            .get("part")
            .and_then(|p| p.as_table())
            .ok_or_else(|| format!("{} must have a [part] table", part_path.display()))?;
        let ds_path = part
            .get("datasheet_path")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("{} must set part.datasheet_path", part_path.display()))?;
        path_to_row.get(ds_path).ok_or_else(|| {
            format!(
                "{} cites missing manifest path {ds_path}",
                part_path.display()
            )
        })?;
        let _url = part
            .get("datasheet_url")
            .and_then(|v| v.as_str())
            .filter(|u| u.starts_with("https://"))
            .ok_or_else(|| {
                format!(
                    "{} must set part.datasheet_url to https",
                    part_path.display()
                )
            })?;
        if !has_page_citation(&value) {
            return Err(format!(
                "{} must cite at least one datasheet page number",
                part_path.display()
            ));
        }
    }
    let gaps = read_gaps(&lib.join("gaps.toml"))?;
    if gaps == 0 {
        return Err("gaps.toml must list parts the harvest could not fetch".into());
    }
    Ok(ResearchHarvestSummary {
        stored_pdfs: rows.len(),
        part_tomls: part_files.len(),
        gaps,
    })
}

struct ManifestRow {
    topic: String,
    kind: String,
    path: String,
    url: String,
    license: String,
    used_for: String,
    stored: String,
}

fn parse_manifest(text: &str) -> Result<Vec<ManifestRow>, String> {
    let mut lines = text.lines();
    let header = lines.next().ok_or("manifest.tsv is empty")?.trim_end();
    if header != "topic\tkind\tpath\turl\ttitle\tretrieved\tlicense\tused_for\tstored" {
        return Err("manifest.tsv header does not match the harvest schema".into());
    }
    let mut rows = Vec::new();
    for (lineno, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() != 9 {
            return Err(format!(
                "manifest line {} has {} columns, expected 9",
                lineno + 2,
                cols.len()
            ));
        }
        rows.push(ManifestRow {
            topic: cols[0].into(),
            kind: cols[1].into(),
            path: cols[2].into(),
            url: cols[3].into(),
            license: cols[6].into(),
            used_for: cols[7].into(),
            stored: cols[8].into(),
        });
    }
    Ok(rows)
}

fn count_pdfs(dir: &Path) -> Result<usize, String> {
    if !dir.is_dir() {
        return Err(format!("{} is not a directory", dir.display()));
    }
    let mut count = 0usize;
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            count = count.saturating_add(count_pdfs(&path)?);
        } else if path.extension().is_some_and(|e| e == "pdf") {
            count += 1;
        }
    }
    Ok(count)
}

fn list_tomls(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "toml") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn has_page_citation(value: &toml::Value) -> bool {
    match value {
        toml::Value::Table(table) => {
            if let Some(toml::Value::Integer(n)) = table.get("page")
                && *n >= 1
            {
                return true;
            }
            table.values().any(has_page_citation)
        }
        toml::Value::Array(items) => items.iter().any(has_page_citation),
        _ => false,
    }
}

fn read_gaps(path: &Path) -> Result<usize, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let value: toml::Value =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let gaps = value
        .get("gap")
        .and_then(|g| g.as_array())
        .ok_or_else(|| format!("{} must have a [[gap]] list", path.display()))?;
    for entry in gaps {
        let table = entry
            .as_table()
            .ok_or_else(|| format!("{} gap entry must be a table", path.display()))?;
        for key in ["id", "manufacturer", "mpn", "reason"] {
            let Some(val) = table.get(key).and_then(|v| v.as_str()) else {
                return Err(format!("{} gap missing {key}", path.display()));
            };
            if val.trim().is_empty() {
                return Err(format!("{} gap {key} must not be empty", path.display()));
            }
        }
    }
    Ok(gaps.len())
}
