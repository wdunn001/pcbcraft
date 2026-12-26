//! Summarise `spike bench` JSON lines for issue #368 (parent #356).
//!
//! Context: the corpus driver appends one object per page plus a trailing `doc` line. This module
//! turns that stream into averages, wrong-page counts, the 3 percent fail rule and a markdown table
//! for the parent issue.
//!
//! Rules: a page counts as wrong when render failed, the bitmap is blank, or reference comparison
//! reports `bad_blocks` above 0.03 or a size mismatch; a document with `open_ok: false` counts every
//! listed page (or one page when unknown) as wrong. The desktop default moves to the reference
//! backend when more than 3 percent of measured pages are wrong for the pure-Rust renderer.
//!
//! Dependencies: `src/bin/spike.rs` (JSON shape), `scripts/run-corpus.py` (writes results.jsonl).
//!
//! Do not: treat this as the app reader API; it is spike output only.

use serde::Deserialize;

/// One page line from `spike bench` stdout.
#[derive(Clone, Debug, Deserialize)]
pub struct PageRow {
    pub kind: String,
    pub tag: String,
    pub page: u32,
    pub ok: bool,
    pub render_ms: f64,
    pub have_ref: bool,
    pub bad_blocks: f64,
    pub fine_bad: f64,
    pub mad: f64,
    pub blank: bool,
    pub size_mismatch: bool,
    pub text_ok: bool,
    pub text_ms: f64,
    pub ref_words: u32,
    pub words_found: u32,
    pub hit_total: u32,
    pub hit_found: u32,
}

/// Trailing document line from `spike bench`.
#[derive(Clone, Debug, Deserialize)]
pub struct DocRow {
    pub kind: String,
    pub tag: String,
    pub open_ok: bool,
    pub pages: Option<u32>,
    pub open_ms: Option<f64>,
    pub peak_rss_kb: Option<u64>,
}

/// Wasm build measurement recorded beside CI (not from the bench stream).
#[derive(Clone, Debug, Deserialize)]
pub struct WasmBuild {
    pub hayro_ok: bool,
    pub hayro_wasm_kb: u32,
    pub oxide_ok: bool,
    pub oxide_wasm_kb: Option<u32>,
}

/// Aggregated metrics for one backend label in the results table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BackendSummary {
    pub pages: u32,
    pub wrong_pages: u32,
    pub mean_render_ms: f64,
    pub mean_text_ms: f64,
    pub mean_peak_rss_kb: f64,
    pub word_recall_pct: f64,
    pub part_token_hit_pct: f64,
}

/// Parse every JSON object on separate lines; unknown fields are ignored.
pub fn parse_lines(input: &str) -> Result<(Vec<PageRow>, Vec<DocRow>), String> {
    let mut pages = Vec::new();
    let mut docs = Vec::new();
    for line in input.lines() {
        let line = line.trim();
        if line.is_empty() || !line.starts_with('{') {
            continue;
        }
        let v: serde_json::Value =
            serde_json::from_str(line).map_err(|e| format!("json: {e} in {line}"))?;
        let kind = v
            .get("kind")
            .and_then(|k| k.as_str())
            .unwrap_or("")
            .to_string();
        if kind == "page" {
            pages.push(
                serde_json::from_value(v).map_err(|e| format!("page row: {e}"))?,
            );
        } else if kind == "doc" {
            docs.push(serde_json::from_value(v).map_err(|e| format!("doc row: {e}"))?);
        }
    }
    Ok((pages, docs))
}

/// True when the spike marks a page as wrongly rendered.
pub fn page_is_wrong(row: &PageRow) -> bool {
    if !row.ok || row.blank {
        return true;
    }
    if row.have_ref && (row.bad_blocks > 0.03 || row.size_mismatch) {
        return true;
    }
    false
}

/// Summarise hayro (pure-Rust) page lines and document peak memory rows.
pub fn summarise_hayro(pages: &[PageRow], docs: &[DocRow]) -> BackendSummary {
    let measured: Vec<&PageRow> = pages.iter().filter(|p| p.kind == "page").collect();
    let rendered_pages = measured.len() as u32;
    let mut wrong = measured.iter().filter(|p| page_is_wrong(p)).count() as u32;
    let mut total_pages = rendered_pages;
    for d in docs {
        if d.kind != "doc" || d.open_ok {
            continue;
        }
        let missed = d.pages.unwrap_or(1);
        total_pages += missed;
        wrong += missed;
    }
    if total_pages == 0 {
        return BackendSummary::default();
    }
    let mean_render_ms = if rendered_pages == 0 {
        0.0
    } else {
        measured.iter().map(|p| p.render_ms).sum::<f64>() / f64::from(rendered_pages)
    };
    let mean_text_ms = if rendered_pages == 0 {
        0.0
    } else {
        measured.iter().map(|p| p.text_ms).sum::<f64>() / f64::from(rendered_pages)
    };
    let (mut gw, mut gn) = (0u64, 0u64);
    let (mut ph, mut pt) = (0u64, 0u64);
    for p in &measured {
        if p.ref_words > 0 {
            gn += u64::from(p.ref_words);
            gw += u64::from(p.words_found);
        }
        if p.hit_total > 0 {
            pt += u64::from(p.hit_total);
            ph += u64::from(p.hit_found);
        }
    }
    let open_docs: Vec<&DocRow> = docs.iter().filter(|d| d.open_ok).collect();
    let mean_peak = if open_docs.is_empty() {
        0.0
    } else {
        open_docs
            .iter()
            .filter_map(|d| d.peak_rss_kb)
            .map(|kb| kb as f64)
            .sum::<f64>()
            / open_docs.len() as f64
    };
    BackendSummary {
        pages: total_pages,
        wrong_pages: wrong,
        mean_render_ms,
        mean_text_ms,
        mean_peak_rss_kb: mean_peak,
        word_recall_pct: if gn > 0 {
            100.0 * gw as f64 / gn as f64
        } else {
            0.0
        },
        part_token_hit_pct: if pt > 0 {
            100.0 * ph as f64 / pt as f64
        } else {
            0.0
        },
    }
}

/// Fraction of measured pages counted wrong (0.0 to 1.0).
pub fn wrong_fraction(summary: &BackendSummary) -> f64 {
    if summary.pages == 0 {
        return 0.0;
    }
    f64::from(summary.wrong_pages) / f64::from(summary.pages)
}

/// Apply the spike fail rule from issue #368.
pub fn recommend_hayro_desktop(summary: &BackendSummary) -> bool {
    wrong_fraction(summary) <= 0.03
}

/// Markdown table comparing hayro with the reference oracle and wasm sizes.
pub fn markdown_table(hayro: &BackendSummary, wasm: &WasmBuild, hayro_default: bool) -> String {
    let wrong_pct = wrong_fraction(hayro) * 100.0;
    let rec = if hayro_default {
        "hayro (pure Rust) for desktop default"
    } else {
        "reference rasteriser for desktop default (fail rule: wrong pages above 3 percent)"
    };
    let wasm_ok = if wasm.hayro_ok { "yes" } else { "no" };
    format!(
        "| Metric | Hayro (pure Rust) | Reference oracle | Wasm hayro |\n\
         | --- | --- | --- | --- |\n\
         | Pages measured | {} | same corpus | n/a |\n\
         | Wrong pages | {} ({wrong_pct:.2}%) | n/a | n/a |\n\
         | Mean render ms/page | {render:.1} | reference PPM | n/a |\n\
         | Mean text ms/page | {text:.1} | reference text | n/a |\n\
         | Mean peak RSS KiB/doc | {rss:.0} | n/a | n/a |\n\
         | Word recall vs reference text % | {word:.1} | n/a | n/a |\n\
         | Part-number-like token hit rate % | {part:.1} | n/a | n/a |\n\
         | Wasm build ok | n/a | n/a | {wasm_ok} |\n\
         | Wasm size KiB | n/a | n/a | {wasm_kb} |\n\
         \nRecommendation: {rec}.",
        hayro.pages,
        hayro.wrong_pages,
        wasm_kb = wasm.hayro_wasm_kb,
        wrong_pct = wrong_pct,
        render = hayro.mean_render_ms,
        text = hayro.mean_text_ms,
        rss = hayro.mean_peak_rss_kb,
        word = hayro.word_recall_pct,
        part = hayro.part_token_hit_pct,
        wasm_ok = wasm_ok,
    )
}