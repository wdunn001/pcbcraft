//! Acceptance tests for issue #368 (spike harness and report).
//!
//! Context: the full 50-part corpus is downloaded at measure time and never committed. These tests
//! use generated PDF fixtures and checked-in sample JSONL so CI proves the harness shape and fail
//! rule without the network.
//!
//! Dependencies: `src/report.rs`, `src/bin/spike.rs`, `corpus-manifest.tsv`, `trait_sketch.rs`.
//!
//! Do not: download datasheets inside tests.

use std::process::Command;
use std::sync::OnceLock;

use datasheet_spike::fixtures;
use datasheet_spike::report::{self, WasmBuild};

fn spike_bin() -> Result<String, String> {
    static PATH: OnceLock<Result<String, String>> = OnceLock::new();
    PATH.get_or_init(|| {
        if let Ok(path) = std::env::var("CARGO_BIN_EXE_spike") {
            return Ok(path);
        }
        let out = Command::new("cargo")
            .args(["build", "--quiet", "--bin", "spike"])
            .current_dir(env!("CARGO_MANIFEST_DIR"))
            .output()
            .map_err(|e| format!("build spike: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "spike build failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        Ok(format!(
            "{}/target/debug/spike",
            env!("CARGO_MANIFEST_DIR")
        ))
    })
    .clone()
}

fn read_fixture(name: &str) -> Result<String, String> {
    std::fs::read_to_string(format!(
        "{}/tests/fixtures/{name}",
        env!("CARGO_MANIFEST_DIR")
    ))
    .map_err(|e| format!("read fixture {name}: {e}"))
}

fn sample_summary() -> Result<report::BackendSummary, String> {
    let sample = read_fixture("sample_results.jsonl")?;
    let (pages, docs) = report::parse_lines(&sample)?;
    Ok(report::summarise_hayro(&pages, &docs))
}

#[test]
fn a_newcomer_runs_the_corpus_harness() -> Result<(), String> {
    let dir = std::env::temp_dir().join("datasheet-spike-harness");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let pdf = dir.join("one.pdf");
    let all = fixtures::all();
    let f = all.first().ok_or("no generated fixture PDFs")?;
    std::fs::write(&pdf, &f.bytes).map_err(|e| e.to_string())?;
    let path = pdf.to_str().ok_or("non-utf8 temp path")?;
    let out = Command::new(spike_bin()?)
        .args(["bench", path, "--pages", "1", "--tag", "fixture"])
        .output()
        .map_err(|e| format!("run bench: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "bench failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let text = String::from_utf8_lossy(&out.stdout);
    if !text.contains("\"kind\":\"page\"") {
        return Err("bench stdout missing page json".into());
    }
    if !text.contains("\"kind\":\"doc\"") {
        return Err("bench stdout missing doc json".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_render_time_metrics() -> Result<(), String> {
    let summary = sample_summary()?;
    let expected = (42.5 + 38.0 + 0.0) / 3.0;
    if (summary.mean_render_ms - expected).abs() > 0.01 {
        return Err(format!(
            "mean_render_ms {:.3}, expected {:.3} from fixture page lines",
            summary.mean_render_ms, expected
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_memory_metrics() -> Result<(), String> {
    let summary = sample_summary()?;
    let expected = (185_000.0 + 92_000.0) / 2.0;
    if (summary.mean_peak_rss_kb - expected).abs() > 0.5 {
        return Err(format!(
            "mean_peak_rss_kb {:.1}, expected {:.1} from open doc rows",
            summary.mean_peak_rss_kb, expected
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_wasm_build_results() -> Result<(), String> {
    let dir = env!("CARGO_MANIFEST_DIR");
    let sample = format!("{dir}/tests/fixtures/sample_results.jsonl");
    let wasm_path = format!("{dir}/tests/fixtures/wasm-build.json");
    let out = Command::new(spike_bin()?)
        .args(["summarize", &sample, &wasm_path])
        .output()
        .map_err(|e| format!("run summarize: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "summarize failed: {}",
            String::from_utf8_lossy(&out.stderr)
        ));
    }
    let table = String::from_utf8_lossy(&out.stdout);
    if !table.contains("| Wasm size KiB | n/a | n/a | 4200 |") {
        return Err("summarize table missing wasm size from wasm-build.json".into());
    }
    if !table.contains("| Wasm build ok | n/a | n/a | yes |") {
        return Err("summarize table missing hayro wasm ok flag".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_wrong_page_counts() -> Result<(), String> {
    let summary = sample_summary()?;
    if summary.pages != 4 {
        return Err(format!(
            "pages {}, expected 4 (three bench pages plus one open failure)",
            summary.pages
        ));
    }
    if summary.wrong_pages != 2 {
        return Err(format!(
            "wrong_pages {}, expected 2 (one bad render plus open failure)",
            summary.wrong_pages
        ));
    }
    if report::wrong_fraction(&summary) <= 0.03 {
        return Err("fixture should trip the 3 percent fail rule".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_word_recall() -> Result<(), String> {
    let summary = sample_summary()?;
    let expected = 100.0 * (76.0 + 58.0) / (80.0 + 60.0);
    if (summary.word_recall_pct - expected).abs() > 0.05 {
        return Err(format!(
            "word_recall_pct {:.2}, expected {:.2}",
            summary.word_recall_pct, expected
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_part_number_token_hit_rate() -> Result<(), String> {
    let summary = sample_summary()?;
    let expected = 100.0 * (9.0 + 7.0) / (10.0 + 8.0);
    if (summary.part_token_hit_pct - expected).abs() > 0.05 {
        return Err(format!(
            "part_token_hit_pct {:.2}, expected {:.2}",
            summary.part_token_hit_pct, expected
        ));
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_the_results_table_on_parent_issue() -> Result<(), String> {
    let sample = read_fixture("sample_results.jsonl")?;
    let (pages, docs) = report::parse_lines(&sample)?;
    let hayro = report::summarise_hayro(&pages, &docs);
    let wasm: WasmBuild = serde_json::from_str(&read_fixture("wasm-build.json")?)
        .map_err(|e| format!("wasm json: {e}"))?;
    let table = report::markdown_table(&hayro, &wasm, report::recommend_hayro_desktop(&hayro));
    if !table.contains("| Metric |") {
        return Err("table missing header".into());
    }
    if !table.contains("Part-number-like token hit rate %") {
        return Err("table should name part-number token metric honestly".into());
    }
    if !table.contains("reference rasteriser") {
        return Err("sample fixture should trip the fail rule in the recommendation line".into());
    }
    Ok(())
}

#[test]
fn a_newcomer_sees_the_trait_sketch_attached() -> Result<(), String> {
    let sketch = std::fs::read_to_string(format!(
        "{}/trait_sketch.rs",
        env!("CARGO_MANIFEST_DIR")
    ))
    .map_err(|e| format!("trait sketch: {e}"))?;
    if !sketch.contains("trait PageRenderer") {
        return Err("trait sketch missing PageRenderer".into());
    }
    if !sketch.contains("trait TextLayer") {
        return Err("trait sketch missing TextLayer".into());
    }
    Ok(())
}

#[test]
fn corpus_manifest_lists_about_fifty_parts() -> Result<(), String> {
    let manifest = std::fs::read_to_string(format!(
        "{}/corpus-manifest.tsv",
        env!("CARGO_MANIFEST_DIR")
    ))
    .map_err(|e| format!("manifest: {e}"))?;
    let rows = manifest.lines().skip(1).filter(|l| !l.trim().is_empty()).count();
    if rows < 50 {
        return Err(format!("expected at least 50 corpus rows, got {rows}"));
    }
    Ok(())
}