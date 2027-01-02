//! `cargo xtask status-data` writes `site/src/data/status.json` from snapshot, sources and ROADMAP.md.
//! # Rules
//! - `DEFAULT_REPO` is the default for `--repo`.
//! - The old tracker is never read.
//! - Git supplies merges, numbered `v*` tags and the ROADMAP timeline when the checkout is a repo.
//! - Refresh, stale snapshots, delivery state, warnings and scrubbing are defined on [`run`], [`state_of`] and [`generate`].
//! # Dependencies
//! - site/src/data/status.schema.json
//! - site/src/data/features.yaml
//! - xtask/src/status_schema.rs
//! - xtask/src/status_git.rs
//! - xtask/tests/fixtures/status/snapshot.json
//! # Do not
//! - Call the network from a test or from a run without `--refresh`.
//! - Count closed issues or promise dates; the page shows evidence only.
use crate::status_schema;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

/// The tracker and code repository the status reads.
pub const DEFAULT_REPO: &str = "wdunn001/pcbcraft";
/// Cached API snapshot, not committed (CI caches it).
const SNAPSHOT_PATH: &str = "site/src/data/status-snapshot.json";
/// ETag cache for conditional requests, not committed.
const CACHE_PATH: &str = "site/src/data/status-cache.json";
/// A snapshot older than this many days fails after a second refresh failure in a row.
const STALE_FAIL_DAYS: u64 = 7;
/// Merges before this instant named old-tracker numbers on `Issues:` lines; later merges use
/// numbers from the home repository (issue #673).
const ISSUES_CURRENT_NUMBERS_FROM: &str = "2026-11-09T00:00:00Z";
/// Generated output, not committed.
const OUT_PATH: &str = "site/src/data/status.json";
/// The committed schema.
const SCHEMA_PATH: &str = "site/src/data/status.schema.json";
/// Feature list shared with the marketing pages.
const FEATURES_PATH: &str = "site/src/data/features.yaml";
/// Owner decision (coordinator default): merged items still tagged needs-owner-test show
/// as Built with `owner_tested: false`. Set to false to show them as awaiting-test.
const UNTESTED_SHOWS_AS_BUILT: bool = true;
/// Tag namespaces from TAGGING.md.
const NAMESPACES: [&str; 13] = [
    "track",
    "kind",
    "area",
    "milestone",
    "crate",
    "conflict",
    "size",
    "machine",
    "priority",
    "status",
    "stage",
    "research",
    "enrich",
];
/// Status values in use (TAGGING.md plus `review`, `split`, `built`, `ready`).
const STATUSES: [&str; 10] = [
    "open",
    "claimed",
    "in-progress",
    "pr-open",
    "needs-owner-test",
    "blocked",
    "review",
    "split",
    "built",
    "ready",
];

/// Cache of ETags and timestamps for conditional requests.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
struct EtagCache {
    /// ETag for the issues list (page 1).
    issues_etag: Option<String>,
    /// ETag for the closed pull request list (page 1).
    #[serde(default)]
    pulls_etag: Option<String>,
    /// ETag for the completed CI runs list.
    #[serde(default)]
    runs_etag: Option<String>,
    /// ETag for the releases list.
    #[serde(default)]
    releases_etag: Option<String>,
    /// ETag for the main branch record.
    #[serde(default)]
    main_etag: Option<String>,
    /// Per-issue updated_at timestamps for incremental updates.
    #[serde(default)]
    issue_timestamps: BTreeMap<u64, String>,
    /// Timestamp of the last successful full refresh.
    last_full: Option<String>,
    /// Timestamp of the last successful incremental update.
    last_incremental: Option<String>,
    /// Refresh failures in a row. Reset on a successful refresh.
    #[serde(default)]
    consecutive_failures: u64,
    /// `fetched_at` of the snapshot this cache belongs to.
    #[serde(default)]
    snapshot_fetched_at: Option<String>,
}

impl EtagCache {
    /// Load the cache from disk, or return a fresh empty cache.
    fn load(root: &Path) -> Result<Self, String> {
        let path = root.join(CACHE_PATH);
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Load the cache only when it belongs to the snapshot on disk.
    fn load_paired(root: &Path, snapshot: Option<&Value>) -> Result<Self, String> {
        let cache = Self::load(root)?;
        let Some(snapshot) = snapshot else {
            return Ok(Self::default());
        };
        let snap_at = snapshot["fetched_at"].as_str().unwrap_or("");
        let cache_at = cache.snapshot_fetched_at.as_deref().unwrap_or("");
        if snap_at.is_empty() || cache_at != snap_at {
            return Ok(Self::default());
        }
        Ok(cache)
    }

    /// Save the cache to disk.
    fn save(&self, root: &Path) -> Result<(), String> {
        let path = root.join(CACHE_PATH);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        let text = render(&self.to_value())?;
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    fn to_value(&self) -> Value {
        json!({
            "issues_etag": self.issues_etag,
            "pulls_etag": self.pulls_etag,
            "runs_etag": self.runs_etag,
            "releases_etag": self.releases_etag,
            "main_etag": self.main_etag,
            "issue_timestamps": self.issue_timestamps,
            "last_full": self.last_full,
            "last_incremental": self.last_incremental,
            "consecutive_failures": self.consecutive_failures,
            "snapshot_fetched_at": self.snapshot_fetched_at,
        })
    }

    /// Return the since parameter for incremental updates, if any.
    fn since(&self) -> Option<&str> {
        if let Some(ts) = self.last_incremental.as_deref() {
            return Some(ts);
        }
        self.last_full.as_deref()
    }
}

/// One GitHub API reply after a GET.
struct ApiReply {
    status: u16,
    body: String,
    etag: Option<String>,
    rate_remaining: Option<u64>,
    /// The raw `Link` header, which names the next page of a list.
    link: Option<String>,
}

/// Counted request total and the last `x-ratelimit-remaining` seen.
#[derive(Debug, Default, Clone)]
struct RequestStats {
    counted: u64,
    rate_remaining: Option<u64>,
}

/// GET against the tracker API. Tests supply a fixture client; production uses curl.
trait ApiClient {
    fn get(&mut self, path: &str, etag: Option<&str>) -> Result<ApiReply, String>;
}

/// Production client: `curl` to `https://api.github.com`.
struct CurlApi;

impl ApiClient for CurlApi {
    fn get(&mut self, path: &str, etag: Option<&str>) -> Result<ApiReply, String> {
        static HEADER_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = HEADER_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let header_path = std::env::temp_dir().join(format!(
            "pcbcraft-status-headers-{}-{seq}",
            std::process::id()
        ));
        let mut cmd = Command::new("curl");
        cmd.args([
            "-sS",
            "-L",
            "-D",
            header_path.to_str().ok_or("header path is not utf-8")?,
            "-o",
            "-",
            "-w",
            "%{http_code}",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            "User-Agent: pcbcraft-xtask",
        ]);
        if let Some(tag) = etag {
            cmd.args(["-H", &format!("If-None-Match: {tag}")]);
        }
        if let Ok(token) = std::env::var("GITHUB_TOKEN")
            && !token.is_empty()
        {
            cmd.args(["-H", &format!("Authorization: Bearer {token}")]);
        }
        cmd.arg(format!("https://api.github.com/{path}"));
        let out = cmd.output().map_err(|e| format!("curl: {e}"))?;
        let stdout = String::from_utf8(out.stdout).map_err(|e| format!("curl output: {e}"))?;
        if stdout.len() < 3 {
            let _ = std::fs::remove_file(&header_path);
            return Err(format!("GitHub API request for {path} returned no status"));
        }
        let (body, code_text) = stdout.split_at(stdout.len() - 3);
        let status: u16 = code_text
            .parse()
            .map_err(|_| format!("GitHub API request for {path} failed (HTTP {code_text})"))?;
        let headers = std::fs::read_to_string(&header_path).unwrap_or_default();
        let _ = std::fs::remove_file(&header_path);
        if !out.status.success() && status != 200 && status != 304 {
            return Err(format!(
                "GitHub API request for {path} failed (HTTP {status})"
            ));
        }
        Ok(ApiReply {
            status,
            body: body.to_string(),
            etag: header_value(&headers, "etag"),
            rate_remaining: header_value(&headers, "x-ratelimit-remaining")
                .and_then(|v| v.parse().ok()),
            link: header_value(&headers, "link"),
        })
    }
}

fn header_value(headers: &str, name: &str) -> Option<String> {
    let want = name.to_ascii_lowercase();
    for line in headers.lines() {
        if let Some((key, value)) = line.split_once(':')
            && key.trim().eq_ignore_ascii_case(&want)
        {
            let trimmed = value.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
}
/// Delivery state of an issue, least advanced first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    Planned,
    Ready,
    InProgress,
    AwaitingTest,
    Built,
    Released,
}

impl State {
    /// The word written to the JSON file.
    pub fn name(self) -> &'static str {
        match self {
            State::Planned => "planned",
            State::Ready => "ready",
            State::InProgress => "in-progress",
            State::AwaitingTest => "awaiting-test",
            State::Built => "built",
            State::Released => "released",
        }
    }
}

/// What the Tags line of an issue says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tags {
    /// Every tag in line order.
    pub all: Vec<String>,
    /// Tags outside the vocabulary.
    pub unknown: Vec<String>,
    /// The `status:` value, if any.
    pub status: Option<String>,
    /// The bare `ready` tag is present.
    pub ready: bool,
    /// The first `milestone:` value.
    pub milestone: Option<String>,
}

impl Tags {
    /// `status:blocked` is an overlay flag, never a state.
    pub fn blocked(&self) -> bool {
        self.status.as_deref() == Some("blocked") || self.all.iter().any(|t| t == "status:blocked")
    }
    /// The issue still waits for the owner to run it.
    pub fn owner_untested(&self) -> bool {
        self.all.iter().any(|t| t == "status:needs-owner-test")
    }
}

/// Merge and CI proof for one issue, as far as the snapshot shows.
#[derive(Clone, Copy, Debug, Default)]
pub struct Evidence {
    /// A pull request naming the issue is merged on main.
    pub merged: bool,
    /// The first completed run on that merge or a later main commit succeeded.
    pub green: bool,
    /// A release was published after the merge.
    pub released: bool,
}

/// Reads line 1 of an issue body. `None` means there is no Tags line.
///
/// # Rules
/// - Only the first line counts (TAGGING.md); tags are the backticked words after `**Tags:**`.
pub fn parse_tags(body: &str) -> Option<Tags> {
    let first = body.lines().next()?.trim();
    let rest = first.strip_prefix("**Tags:**")?;
    let mut tags = Tags::default();
    for part in rest.split('`').skip(1).step_by(2) {
        let tag = part.trim();
        if tag.is_empty() {
            continue;
        }
        tags.all.push(tag.to_string());
        match tag.split_once(':') {
            None if tag == "ready" => tags.ready = true,
            Some((ns, value)) if NAMESPACES.contains(&ns) => {
                if ns == "status" {
                    if STATUSES.contains(&value) {
                        tags.status = Some(value.to_string());
                    } else {
                        tags.unknown.push(tag.to_string());
                    }
                }
                if ns == "milestone" && tags.milestone.is_none() {
                    tags.milestone = Some(value.to_string());
                }
            }
            Some(("owner-decision", _)) => {}
            _ if tag == "owner-decision" => {}
            _ => tags.unknown.push(tag.to_string()),
        }
    }
    Some(tags)
}

/// Delivery state of one issue: the tags alone, lifted by evidence.
///
/// # Rules
/// - Built needs a merge and a first green CI run on the merge commit or later.
/// - Released needs a numbered `v*` tag on the merge in git, or outside git a published release after the merge.
/// - All other states come from the Tags line.
/// - A `status:built` tag without merge and green evidence reads as awaiting-test and the run warns.
/// - `blocked` never changes the state.
pub fn state_of(tags: &Tags, evidence: &Evidence) -> State {
    if evidence.merged && evidence.green {
        if evidence.released {
            return State::Released;
        }
        if tags.owner_untested() && !UNTESTED_SHOWS_AS_BUILT {
            return State::AwaitingTest;
        }
        return State::Built;
    }
    match tags.status.as_deref() {
        Some("needs-owner-test") | Some("built") => State::AwaitingTest,
        Some("claimed") | Some("in-progress") | Some("pr-open") | Some("review") => {
            State::InProgress
        }
        Some("ready") => State::Ready,
        _ if tags.ready => State::Ready,
        _ => State::Planned,
    }
}

/// All `#N` numbers in a text, without parentheticals that point at epics or parents.
pub fn refs(text: &str) -> Vec<u64> {
    let mut kept = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('(') {
        kept.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        let (inner, after) = match tail.find(')') {
            Some(close) => (&tail[..close], &tail[close + 1..]),
            None => (tail, ""),
        };
        let lower = inner.trim_start().to_lowercase();
        if !(lower.starts_with("epic")
            || lower.starts_with("child of")
            || lower.starts_with("parent"))
        {
            kept.push_str(inner);
        }
        kept.push(' ');
        rest = after;
    }
    kept.push_str(rest);
    all_refs(&kept)
}

/// Every `#N` (or `{{PCBREF:N}}`) in a text, in order, without duplicates.
fn all_refs(text: &str) -> Vec<u64> {
    let mut out = Vec::new();
    // Migrated issue bodies write references as {{PCBREF:N}} with the old number.
    let text = text.replace("{{PCBREF:", "#");
    let bytes: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == '#' {
            let mut j = i + 1;
            let mut n = String::new();
            while j < bytes.len() && bytes[j].is_ascii_digit() {
                n.push(bytes[j]);
                j += 1;
            }
            if let Ok(v) = n.parse::<u64>()
                && v > 0
                && !out.contains(&v)
            {
                out.push(v);
            }
            i = j.max(i + 1);
        } else {
            i += 1;
        }
    }
    out
}

/// True when a merged pull's `Issues:` line should be read as home-repository numbers.
fn merge_issues_use_current_numbers(merged_at: &str) -> bool {
    merged_at >= ISSUES_CURRENT_NUMBERS_FROM
}

/// Turns a reference in old-tracker or fork numbering into a fork issue number.
struct Resolver {
    /// Old tracker number to fork number (from the "Migrated from" line).
    migrated: HashMap<u64, u64>,
    /// Fork numbers present in the snapshot.
    known: BTreeSet<u64>,
    /// References whose digit is both a live issue and another issue's migration key.
    ambiguous_refs: usize,
    ambiguous_examples: BTreeSet<u64>,
}

impl Resolver {
    /// True when `n` names a live issue and another issue's old tracker number.
    fn is_ambiguous(&self, n: u64) -> bool {
        self.known.contains(&n) && self.migrated.get(&n).is_some_and(|fork| *fork != n)
    }

    /// Counts one ambiguous reference for [`generate`] warning text.
    fn note_ambiguity(&mut self, n: u64) {
        if self.is_ambiguous(n) {
            self.ambiguous_refs += 1;
            self.ambiguous_examples.insert(n);
        }
    }

    /// Old numbers win for bodies, feature evidence and dependencies when the digit is both a
    /// live issue and another issue's migration key.
    fn resolve(&mut self, n: u64) -> Option<u64> {
        self.note_ambiguity(n);
        match (self.migrated.get(&n).copied(), self.known.contains(&n)) {
            (Some(fork), true) if fork != n => Some(fork),
            (Some(fork), _) => Some(fork),
            (None, true) => Some(n),
            (None, false) => None,
        }
    }
    /// Home-repository numbers win on `Issues:` lines when [`merge_issues_use_current_numbers`]
    /// is true; otherwise resolution matches [`resolve`].
    fn resolve_merge(&mut self, n: u64, current_numbers: bool) -> Option<u64> {
        if current_numbers {
            if self.known.contains(&n) {
                return Some(n);
            }
            return self.migrated.get(&n).copied();
        }
        self.note_ambiguity(n);
        match (self.migrated.get(&n).copied(), self.known.contains(&n)) {
            (Some(fork), true) if fork != n => Some(fork),
            (Some(fork), _) => Some(fork),
            (None, true) => Some(n),
            (None, false) => None,
        }
    }
    /// Resolves a list, dropping what matches nothing and returning the dropped count.
    fn resolve_all(&mut self, list: &[u64]) -> (Vec<u64>, usize) {
        let mut out = Vec::new();
        let mut missed = 0;
        for n in list {
            match self.resolve(*n) {
                Some(v) => {
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
                None => missed += 1,
            }
        }
        out.sort_unstable();
        (out, missed)
    }

    /// Resolves a feature entry's references. An explicit `issues:` list is written against this
    /// tracker, so a number that names an issue here is that issue. `issue:` evidence may predate
    /// the move and goes through [`Resolver::resolve_all`].
    fn resolve_feature(&mut self, entry: &FeatureEntry) -> (Vec<u64>, usize) {
        let ids = listed_issue_numbers(entry);
        let (listed, evidence) = ids.split_at(entry.issues.len());
        let (current, mut other): (Vec<u64>, Vec<u64>) =
            listed.iter().copied().partition(|n| self.known.contains(n));
        other.extend_from_slice(evidence);
        let (mut out, missed) = self.resolve_all(&other);
        out.extend(current);
        out.sort_unstable();
        out.dedup();
        (out, missed)
    }

    /// Like [`resolve_all`] but uses [`resolve_merge`] for pull request `Issues:` lines.
    fn resolve_merge_all(&mut self, list: &[u64], current_numbers: bool) -> (Vec<u64>, usize) {
        let mut out = Vec::new();
        let mut missed = 0;
        for n in list {
            match self.resolve_merge(*n, current_numbers) {
                Some(v) => {
                    if !out.contains(&v) {
                        out.push(v);
                    }
                }
                None => missed += 1,
            }
        }
        out.sort_unstable();
        (out, missed)
    }
}

/// One merged pull request with its CI proof.
#[derive(Clone, Debug)]
struct Merge {
    pr: u64,
    title: String,
    url: String,
    sha: String,
    merged_at: String,
    ci: Option<Value>,
    in_release: bool,
}

impl Merge {
    /// JSON form used inside issues and features.
    fn to_json(&self) -> Value {
        json!({"pr": self.pr, "title": self.title, "url": self.url, "merge_sha": self.sha,
               "merged_at": self.merged_at, "ci": self.ci.clone().unwrap_or(Value::Null)})
    }
}

/// The first green run on `sha` or, failing that, the earliest green run created at or
/// after `merged_at` (red and cancelled runs are common, so a later green run proves it).
fn first_green(runs: &[Value], sha: &str, merged_at: &str) -> Option<Value> {
    let green: Vec<&Value> = runs
        .iter()
        .filter(|r| r["conclusion"].as_str() == Some("success"))
        .collect();
    let exact = green
        .iter()
        .filter(|r| r["head_sha"].as_str() == Some(sha))
        .min_by(|a, b| a["created_at"].as_str().cmp(&b["created_at"].as_str()));
    let later = green
        .iter()
        .filter(|r| r["created_at"].as_str().unwrap_or("") >= merged_at)
        .min_by(|a, b| a["created_at"].as_str().cmp(&b["created_at"].as_str()));
    exact.or(later).map(|r| {
        json!({
            "url": r["url"],
            "head_sha": r["head_sha"],
            "created_at": r["created_at"],
            "conclusion": r["conclusion"],
        })
    })
}

/// Text field of a JSON object, empty when absent.
fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Entry of the feature list.
#[derive(Debug, Default, Clone)]
pub struct FeatureEntry {
    pub id: String,
    pub area: String,
    pub name: String,
    pub status: String,
    pub maturity: String,
    pub claim: String,
    pub evidence: Vec<String>,
    pub issues: Vec<u64>,
    pub platforms: BTreeMap<String, String>,
}

/// Parses the flat `features.yaml` layout: `- area: x` starts an entry, two-space
/// `key: value` lines follow. Lists are inline `[a, b]` or a block after `key:` with
/// indented `- item` lines.
pub fn parse_features(text: &str) -> Vec<FeatureEntry> {
    let mut out: Vec<FeatureEntry> = Vec::new();
    let mut block_list: Option<&str> = None;
    let unquote = |v: &str| v.trim().trim_matches('"').trim_matches('\'').to_string();
    let list = |v: &str| -> Vec<String> {
        v.trim()
            .trim_start_matches('[')
            .trim_end_matches(']')
            .split(',')
            .map(unquote)
            .filter(|x| !x.is_empty())
            .collect()
    };
    let push_block_item = |entry: &mut FeatureEntry, key: &str, item: &str| {
        let item = unquote(item);
        if item.is_empty() {
            return;
        }
        match key {
            "evidence" => entry.evidence.push(item),
            "issues" => {
                if let Ok(n) = item.trim_start_matches('#').parse::<u64>() {
                    entry.issues.push(n);
                }
            }
            "platforms" => {
                if let Some((platform, tier)) = item.split_once(':') {
                    entry
                        .platforms
                        .insert(platform.trim().to_string(), tier.trim().to_string());
                }
            }
            _ => {}
        }
    };
    let is_entry_field = |raw: &str| -> bool {
        let Some(rest) = raw.strip_prefix("  ") else {
            return false;
        };
        !rest.starts_with('-') && rest.contains(':')
    };
    for raw in text.lines() {
        if raw.trim_start().starts_with('#') || raw.trim().is_empty() {
            continue;
        }
        if let Some(key) = block_list {
            let trimmed = raw.trim_start();
            if let Some(item) = trimmed.strip_prefix("- ") {
                if !raw.starts_with("- ") {
                    if let Some(entry) = out.last_mut() {
                        push_block_item(entry, key, item);
                    }
                    continue;
                }
            } else if raw.starts_with("    ") && !trimmed.starts_with('-') {
                if let Some(entry) = out.last_mut() {
                    match key {
                        "evidence" => {
                            if let Some(last) = entry.evidence.last_mut() {
                                last.push(' ');
                                last.push_str(trimmed);
                            }
                        }
                        "issues" | "platforms" => {}
                        _ => {}
                    }
                }
                continue;
            }
            if is_entry_field(raw) || raw.starts_with("- ") {
                block_list = None;
            }
        }
        let (starts, body) = match raw.strip_prefix("- ") {
            Some(b) => (true, b),
            None => (false, raw.trim_start()),
        };
        if starts {
            block_list = None;
            out.push(FeatureEntry::default());
        }
        let Some((key, value)) = body.split_once(':') else {
            continue;
        };
        let Some(entry) = out.last_mut() else {
            continue;
        };
        match key.trim() {
            "id" => entry.id = unquote(value),
            "area" => entry.area = unquote(value),
            "name" | "title" => {
                if entry.name.is_empty() {
                    entry.name = unquote(value);
                }
            }
            "status" => entry.status = unquote(value),
            "maturity" => entry.maturity = unquote(value),
            "claim" => entry.claim = unquote(value),
            "evidence" => {
                if value.trim().is_empty() {
                    block_list = Some("evidence");
                } else {
                    block_list = None;
                    entry.evidence = list(value);
                }
            }
            "issues" => {
                if value.trim().is_empty() {
                    block_list = Some("issues");
                } else {
                    block_list = None;
                    entry.issues = list(value)
                        .iter()
                        .filter_map(|v| v.trim_start_matches('#').parse().ok())
                        .collect();
                }
            }
            "platforms" => {
                if value.trim().is_empty() {
                    block_list = Some("platforms");
                } else {
                    block_list = None;
                    for item in list(value) {
                        push_block_item(entry, "platforms", &item);
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Stable id for a feature entry: explicit `id` or a slug of area and name.
pub fn feature_id(entry: &FeatureEntry) -> String {
    if !entry.id.is_empty() {
        return entry.id.clone();
    }
    slug(&format!("{} {}", entry.area, entry.name))
}

/// Issue numbers that join a feature to tracker state: explicit `issues:` plus `issue:` evidence.
fn listed_issue_numbers(entry: &FeatureEntry) -> Vec<u64> {
    let mut ids = entry.issues.clone();
    for e in &entry.evidence {
        if let Some(("issue", v)) = e.split_once(':') {
            ids.extend(all_refs(v));
        }
    }
    ids
}

/// Default platform tiers for a marketing status mark when the entry sets none.
///
/// `browser` and `available` use tier 2 for the browser build (released but not fully tested).
/// `desktop` and unknown marks keep the browser at tier 3 until the entry overrides it.
fn default_platforms(status: &str) -> Value {
    let (desktop, browser) = match status {
        "browser" => ("tier-1", "tier-2"),
        "available" => ("tier-1", "tier-2"),
        "desktop" => ("tier-1", "tier-3"),
        _ => ("tier-1", "tier-3"),
    };
    json!({ "desktop": desktop, "browser": browser })
}

/// Default tiers with named platforms from the entry replacing only their keys.
fn merge_platforms(status: &str, overrides: &BTreeMap<String, String>) -> Value {
    let mut platforms = default_platforms(status);
    if let Some(obj) = platforms.as_object_mut() {
        for (platform, tier) in overrides {
            obj.insert(platform.clone(), json!(tier));
        }
    }
    platforms
}

/// True when an issue row carries `kind:epic`.
fn is_epic_issue(issue: &Value) -> bool {
    let from_tags_array = issue
        .get("tags")
        .and_then(Value::as_array)
        .is_some_and(|tags| tags.iter().any(|t| t.as_str() == Some("kind:epic")));
    if from_tags_array {
        return true;
    }
    issue
        .get("tags_line")
        .and_then(Value::as_str)
        .and_then(parse_tags)
        .is_some_and(|tags| tags.all.iter().any(|t| t == "kind:epic"))
}

/// Ranks delivery states for comparisons. Lower is less advanced.
fn state_rank(name: &str) -> u8 {
    match name {
        "planned" => 0,
        "ready" => 1,
        "in-progress" => 2,
        "awaiting-test" => 3,
        "built" => 4,
        "released" => 5,
        _ => 0,
    }
}

/// Lower-case ASCII slug used as a feature id.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

/// A checklist line of ROADMAP.md.
#[derive(Debug, Clone)]
pub struct RoadmapLine {
    pub milestone: String,
    pub text: String,
    pub checked: bool,
    pub subset: bool,
    pub refs: Vec<u64>,
}

/// Parses `## Mx: title` headings and `- [x]` / `- [ ]` lines under them.
pub fn parse_roadmap(text: &str) -> Vec<RoadmapLine> {
    let mut milestone = String::new();
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            milestone = h.split(':').next().unwrap_or("").trim().to_string();
        } else if let Some(item) = line.strip_prefix("- [") {
            let checked = item.starts_with('x');
            let Some(body) = item.get(3..) else { continue };
            out.push(RoadmapLine {
                milestone: milestone.clone(),
                text: body.trim().to_string(),
                checked,
                subset: body.to_lowercase().contains("subset"),
                refs: all_refs(body),
            });
        }
    }
    out
}

/// Maps test function names to the file that defines them, scanning `.rs` files under
/// `crates`, `apps` and `xtask`. A name counts only with a test attribute just above it.
pub fn scan_tests(root: &Path) -> HashMap<String, String> {
    fn walk(dir: &Path, root: &Path, out: &mut HashMap<String, String>) {
        let Ok(read) = std::fs::read_dir(dir) else {
            return;
        };
        let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for path in paths {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if name != "target" && name != "node_modules" && name != "fixtures" {
                    walk(&path, root, out);
                }
            } else if name.ends_with(".rs") {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let lines: Vec<&str> = text.lines().collect();
                for (i, line) in lines.iter().enumerate() {
                    let Some(after) = line.trim_start().strip_prefix("fn ") else {
                        continue;
                    };
                    let fname: String = after
                        .chars()
                        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                        .collect();
                    let from = i.saturating_sub(3);
                    let is_test = lines
                        .get(from..i)
                        .map(|above| {
                            above
                                .iter()
                                .any(|l| l.contains("#[test]") || l.contains("::test]"))
                        })
                        .unwrap_or(false);
                    if is_test && !fname.is_empty() {
                        out.entry(fname).or_insert_with(|| rel.clone());
                    }
                }
            }
        }
    }
    let mut out = HashMap::new();
    for dir in ["crates", "apps", "xtask"] {
        walk(&root.join(dir), root, &mut out);
    }
    out
}

/// True when a whitespace-delimited token names an internal host, address or path.
fn is_internal(token: &str) -> bool {
    let t = token.to_lowercase();
    if [
        "/home/", "/srv/", "/users/", "/mnt/", "/tmp/", "@local", "quasarke", "c:\\", "~/",
    ]
    .iter()
    .any(|p| t.contains(p))
    {
        return true;
    }
    if [".lan", ".home", ".internal", ".local"]
        .iter()
        .any(|suffix| {
            t.trim_end_matches(|c: char| !c.is_ascii_alphanumeric())
                .ends_with(suffix)
        })
    {
        return true;
    }
    t.split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .any(|piece| {
            let groups: Vec<&str> = piece.split('.').collect();
            groups.len() == 4 && groups.iter().all(|g| !g.is_empty() && g.len() <= 3)
        })
}

/// Replaces internal tokens in every string of the tree and returns how many it changed.
fn scrub(value: &mut Value) -> usize {
    match value {
        Value::String(text) => {
            if text.split_whitespace().any(is_internal) {
                let cleaned: Vec<&str> = text
                    .split_whitespace()
                    .map(|w| if is_internal(w) { "[removed]" } else { w })
                    .collect();
                *text = cleaned.join(" ");
                1
            } else {
                0
            }
        }
        Value::Array(list) => list.iter_mut().map(scrub).sum(),
        Value::Object(map) => map.values_mut().map(scrub).sum(),
        _ => 0,
    }
}

/// Builds the status document from a snapshot and the repository files. Pure: no I/O.
///
/// # Rules
/// - `generated_at` is the snapshot time.
/// - Two runs on one snapshot are identical.
/// - Issues and warnings are sorted.
/// - Warning text is one line per kind, never one line per merge.
/// - A `test:` feature name must match a `#[test]` function; misses are listed under `missing_tests`.
/// - Unknown tags, a missing Tags line, bad issue refs and ambiguous issue numbers add warnings.
/// - Internal hosts, addresses and paths are scrubbed from string values before write.
/// - If scrubbed tokens still appear in the rendered JSON, the run refuses to publish it.
///
/// # Dependencies
/// - site/src/data/status.schema.json (the shape of the result)
pub fn generate(
    snapshot: &Value,
    features_yaml: &str,
    roadmap_md: &str,
    tests: &HashMap<String, String>,
    stale: bool,
) -> Result<Value, String> {
    let empty = Vec::new();
    let list = |key: &str| {
        snapshot
            .get(key)
            .and_then(Value::as_array)
            .unwrap_or(&empty)
            .clone()
    };
    let runs = list("runs");
    let releases: Vec<Value> = list("releases")
        .into_iter()
        .filter(|r| numbered_release_tag(s(r, "tag")))
        .collect();
    let first_release = releases
        .iter()
        .map(|r| s(r, "published_at").to_string())
        .filter(|t| !t.is_empty())
        .min();
    let latest_release = releases
        .iter()
        .max_by(|a, b| s(a, "published_at").cmp(s(b, "published_at")))
        .map(|r| s(r, "tag").to_string());
    let mut warnings: Vec<String> = Vec::new();

    // Issues from the snapshot; pull requests never reach it, but drop any that did.
    let raw_issues: Vec<Value> = list("issues")
        .into_iter()
        .filter(|i| i.get("pull_request").is_none())
        .collect();
    let mut resolver = Resolver {
        migrated: HashMap::new(),
        known: BTreeSet::new(),
        ambiguous_refs: 0,
        ambiguous_examples: BTreeSet::new(),
    };
    for issue in &raw_issues {
        let n = issue["number"].as_u64().unwrap_or(0);
        resolver.known.insert(n);
        if let Some(old) = issue["migrated_from"].as_u64() {
            resolver.migrated.insert(old, n);
        }
    }

    // Merged pull requests and their issue references.
    let mut pulls: Vec<Value> = list("pulls")
        .into_iter()
        .filter(|p| !s(p, "merged_at").is_empty())
        .collect();
    pulls.sort_by(|a, b| {
        (s(a, "merged_at"), a["number"].as_u64()).cmp(&(s(b, "merged_at"), b["number"].as_u64()))
    });
    let mut merges_by_issue: BTreeMap<u64, Vec<Merge>> = BTreeMap::new();
    let (mut unnamed, mut unmatched) = (0usize, 0usize);
    for pull in &pulls {
        let from_issues = refs(s(pull, "issues_line").trim_start_matches("Issues:"));
        let current_numbers = merge_issues_use_current_numbers(s(pull, "merged_at"));
        let (resolved, missed) = if from_issues.is_empty() {
            resolver.resolve_all(&all_refs(s(pull, "title")))
        } else {
            resolver.resolve_merge_all(&from_issues, current_numbers)
        };
        unmatched += missed;
        if resolved.is_empty() {
            unnamed += 1;
            continue;
        }
        let merge = Merge {
            pr: pull["number"].as_u64().unwrap_or(0),
            title: s(pull, "title").to_string(),
            url: s(pull, "url").to_string(),
            sha: s(pull, "merge_sha").to_string(),
            merged_at: s(pull, "merged_at").to_string(),
            ci: first_green(&runs, s(pull, "merge_sha"), s(pull, "merged_at")),
            in_release: pull["in_release"].as_bool().unwrap_or(false),
        };
        for n in resolved {
            merges_by_issue.entry(n).or_default().push(merge.clone());
        }
    }
    if unnamed > 0 {
        warnings.push(format!(
            "{unnamed} merged pull requests name no tracked issue"
        ));
    }
    if unmatched > 0 {
        warnings.push(format!(
            "{unmatched} issue references in merged pull requests match no issue"
        ));
    }

    // Per-issue state.
    let mut issues_out: Vec<Value> = Vec::new();
    let mut state_of_issue: BTreeMap<u64, State> = BTreeMap::new();
    let (mut no_tags, mut built_unproven) = (Vec::new(), 0usize);
    let mut unknown_tags: BTreeMap<String, usize> = BTreeMap::new();
    let mut counts: BTreeMap<&'static str, u64> = BTreeMap::new();
    for state in [
        State::Planned,
        State::Ready,
        State::InProgress,
        State::AwaitingTest,
        State::Built,
        State::Released,
    ] {
        counts.insert(state.name(), 0);
    }
    let mut sorted_issues = raw_issues.clone();
    sorted_issues.sort_by_key(|i| i["number"].as_u64().unwrap_or(0));
    for issue in &sorted_issues {
        let number = issue["number"].as_u64().unwrap_or(0);
        let tags = parse_tags(s(issue, "tags_line")).unwrap_or_else(|| {
            no_tags.push(number);
            Tags::default()
        });
        for tag in &tags.unknown {
            *unknown_tags.entry(tag.clone()).or_default() += 1;
        }
        let merges = merges_by_issue.get(&number).cloned().unwrap_or_default();
        let proven = merges.iter().any(|m| m.ci.is_some());
        let git_tags = snapshot.get("git_release_tags").and_then(Value::as_bool) == Some(true);
        let released = if git_tags {
            proven && merges.iter().any(|m| m.ci.is_some() && m.in_release)
        } else {
            proven
                && first_release
                    .as_ref()
                    .map(|t| merges.iter().any(|m| m.ci.is_some() && &m.merged_at <= t))
                    .unwrap_or(false)
        };
        let state = state_of(
            &tags,
            &Evidence {
                merged: !merges.is_empty(),
                green: proven,
                released,
            },
        );
        if tags.status.as_deref() == Some("built") && state < State::Built {
            built_unproven += 1;
        }
        let (blocked_by, _) = resolver.resolve_all(&refs(s(issue, "depends_line")));
        let blocked_by: Vec<u64> = blocked_by.into_iter().filter(|b| *b != number).collect();
        *counts.entry(state.name()).or_default() += 1;
        state_of_issue.insert(number, state);
        let mut row = json!({
            "number": number, "title": s(issue, "title"), "url": s(issue, "url"),
            "state": state.name(), "blocked": tags.blocked(), "blocked_by": blocked_by,
            "owner_tested": !tags.owner_untested(),
            "milestone": tags.milestone.clone().map(Value::from).unwrap_or(Value::Null),
            "tags": tags.all, "merges": merges.iter().map(Merge::to_json).collect::<Vec<_>>(),
        });
        // `check_feature_rules` reads this to resolve references as this function does.
        if let Some(old) = issue["migrated_from"].as_u64() {
            row["migrated_from"] = old.into();
        }
        issues_out.push(row);
    }
    if !no_tags.is_empty() {
        let shown: Vec<String> = no_tags.iter().take(10).map(|n| format!("#{n}")).collect();
        warnings.push(format!(
            "{} issues have no Tags line ({})",
            no_tags.len(),
            shown.join(", ")
        ));
    }
    for (tag, count) in &unknown_tags {
        warnings.push(format!("unknown tag `{tag}` on {count} issues"));
    }
    if built_unproven > 0 {
        warnings.push(format!("{built_unproven} issues are tagged status:built without a merge on main and a green run"));
    }
    // Features.
    let issue_row =
        |n: u64| -> Option<&Value> { issues_out.iter().find(|i| i["number"].as_u64() == Some(n)) };
    let least = |ns: &[u64]| -> Option<State> {
        ns.iter()
            .filter_map(|n| state_of_issue.get(n))
            .min()
            .copied()
    };
    let least_non_epic = |ns: &[u64]| -> Option<State> {
        let linked: Vec<u64> = ns
            .iter()
            .copied()
            .filter(|n| issue_row(*n).is_none_or(|row| !is_epic_issue(row)))
            .collect();
        if linked.is_empty() {
            None
        } else {
            least(&linked)
        }
    };
    let mut features_out: Vec<Value> = Vec::new();
    let mut seen_ids: BTreeSet<String> = BTreeSet::new();
    let (mut tested, mut untested) = (0u64, 0u64);
    for entry in parse_features(features_yaml) {
        let (mut commands, mut mcp, mut wanted) = (Vec::new(), Vec::new(), Vec::new());
        for e in &entry.evidence {
            match e.split_once(':') {
                Some(("command", v)) => commands.push(v.to_string()),
                Some(("mcp", v)) => mcp.push(v.to_string()),
                Some(("test", v)) => wanted.push(v.to_string()),
                _ => {}
            }
        }
        let (issue_numbers, missed) = resolver.resolve_feature(&entry);
        if missed > 0 {
            warnings.push(format!(
                "feature `{}` lists {missed} issues that match no issue",
                feature_id(&entry)
            ));
        }
        let mut merges: BTreeMap<u64, Merge> = BTreeMap::new();
        for n in &issue_numbers {
            for m in merges_by_issue.get(n).into_iter().flatten() {
                merges.insert(m.pr, m.clone());
            }
        }
        let ci = merges
            .values()
            .max_by(|a, b| a.merged_at.cmp(&b.merged_at))
            .and_then(|m| m.ci.clone());
        let (mut found, mut missing) = (Vec::new(), Vec::new());
        wanted.sort();
        wanted.dedup();
        for name in wanted {
            match tests.get(&name) {
                Some(file) => found.push(json!({"name": name, "file": file})),
                None => missing.push(name),
            }
        }
        let proof = if found.is_empty() {
            "no-test"
        } else {
            "tested"
        };
        if found.is_empty() {
            untested += 1
        } else {
            tested += 1
        }
        let mut id = feature_id(&entry);
        if !seen_ids.insert(id.clone()) {
            warnings.push(format!(
                "feature id `{id}` is listed twice; the later entry got a suffix"
            ));
            id = format!("{id}-2");
            seen_ids.insert(id.clone());
        }
        let maturity = if entry.maturity.is_empty() {
            "alpha".to_string()
        } else {
            entry.maturity.clone()
        };
        let platforms = merge_platforms(&entry.status, &entry.platforms);
        features_out.push(json!({
            "id": id, "area": entry.area, "title": entry.name, "listed_status": entry.status,
            "maturity": maturity,
            "platforms": platforms,
            "state": least_non_epic(&issue_numbers).map(State::name).unwrap_or("unlinked"),
            "issues": issue_numbers, "merges": merges.values().map(Merge::to_json).collect::<Vec<_>>(),
            "ci": ci.unwrap_or(Value::Null), "tests": found, "missing_tests": missing,
            "proof": proof, "commands": commands, "mcp_tools": mcp,
        }));
    }
    features_out.sort_by(|a, b| s(a, "id").cmp(s(b, "id")));

    // Roadmap lines and drift against the checkbox.
    let mut roadmap_out: Vec<Value> = Vec::new();
    for line in parse_roadmap(roadmap_md) {
        let (numbers, _) = resolver.resolve_all(&line.refs);
        let state = least(&numbers);
        let all_built = !numbers.is_empty()
            && numbers.iter().all(|n| {
                state_of_issue
                    .get(n)
                    .map(|s| *s >= State::Built)
                    .unwrap_or(false)
            });
        if !line.subset {
            if line.checked && state.map(|s| s < State::Built).unwrap_or(false) {
                warnings.push(format!(
                    "roadmap drift: checked but not built: {}",
                    short(&line.text)
                ));
            } else if !line.checked && all_built {
                warnings.push(format!(
                    "roadmap drift: every issue built but unchecked: {}",
                    short(&line.text)
                ));
            }
        }
        roadmap_out.push(json!({
            "milestone": line.milestone, "text": line.text, "checked": line.checked,
            "scope": if line.subset { "subset" } else { "full" }, "issues": numbers,
            "state": state.map(State::name).unwrap_or("unlinked"),
        }));
    }

    // Source block.
    let mut last_green: Option<&Value> = None;
    for run in &runs {
        if run["conclusion"].as_str() == Some("success")
            && last_green
                .map(|g| s(run, "created_at") > s(g, "created_at"))
                .unwrap_or(true)
        {
            last_green = Some(run);
        }
    }
    let last_green_ci = last_green
        .map(|r| {
            json!({
                "url": r["url"],
                "head_sha": r["head_sha"],
                "created_at": r["created_at"],
                "conclusion": r["conclusion"],
            })
        })
        .unwrap_or(Value::Null);
    let mut doc = json!({
        "schema_version": 1,
        "generated_at": s(snapshot, "fetched_at"),
        "stale": stale,
        "source": {
            "repo": s(snapshot, "repo"),
            "main_sha": snapshot.get("main_sha").cloned().unwrap_or(Value::Null),
            "last_green_ci": last_green_ci,
            "latest_release": latest_release.map(Value::from).unwrap_or(Value::Null),
            "api_requests": snapshot.get("api_requests").and_then(Value::as_u64).unwrap_or(0),
        },
        "counts": {"issues_by_state": counts, "features_by_proof": {"tested": tested, "no-test": untested}},
        "features": features_out, "roadmap": roadmap_out, "issues": issues_out, "warnings": [],
        "timeline": snapshot
            .get("timeline")
            .cloned()
            .unwrap_or_else(crate::status_git::empty_timeline),
    });
    let removed = scrub(&mut doc);
    if removed > 0 {
        warnings.push(format!(
            "{removed} text values had internal hosts, addresses or paths removed"
        ));
    }
    if resolver.ambiguous_refs > 0 {
        let shown: Vec<String> = resolver
            .ambiguous_examples
            .iter()
            .take(10)
            .map(|n| format!("#{n}"))
            .collect();
        warnings.push(format!(
            "{} issue references match both a current issue and another issue's old number ({})",
            resolver.ambiguous_refs,
            shown.join(", ")
        ));
    }
    warnings.sort();
    if let Some(w) = doc.get_mut("warnings") {
        *w = json!(warnings);
    }
    let rendered = render(&doc)?;
    if let Some(bad) = ["192.168.", "/home/", "/srv/", "@local", "quasarke"]
        .iter()
        .find(|p| rendered.contains(**p))
    {
        return Err(format!(
            "output still contains `{bad}`; refusing to publish it"
        ));
    }
    Ok(doc)
}

/// First 80 characters of a text, for warnings.
fn short(text: &str) -> String {
    text.chars().take(80).collect()
}

/// Pretty JSON with sorted keys and one trailing newline.
pub fn render(doc: &Value) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(doc).map_err(|e| e.to_string())?;
    text.push('\n');
    Ok(text)
}

/// Keeps the fields the status needs from one raw API issue; `None` for pull requests.
pub fn trim_issue(item: &Value) -> Option<Value> {
    if item.get("pull_request").is_some() {
        return None;
    }
    let body = s(item, "body");
    let tags_line = body.lines().next().unwrap_or("");
    let migrated_from = body.lines().find_map(|l| {
        let rest = l.strip_prefix("Migrated from `")?;
        let n = rest.split('#').nth(1)?;
        n.chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse::<u64>()
            .ok()
    });
    // The "Depends on" / "Blocked by" lines, plus the lines under a "## Depends on" heading.
    let mut depends: Vec<&str> = Vec::new();
    let mut under_heading = false;
    for line in body.lines() {
        let plain = line.trim_start_matches(['#', ' ']).to_lowercase();
        if line.starts_with("## ") {
            under_heading = plain.starts_with("depends on") || plain.starts_with("blocked by");
        } else if under_heading
            || plain.starts_with("depends on")
            || plain.starts_with("blocked by")
        {
            depends.push(line);
        }
    }
    let depends_text = depends.join(" ");
    Some(json!({
        "number": item["number"], "title": s(item, "title"), "url": s(item, "html_url"),
        "state": s(item, "state"), "tags_line": tags_line, "migrated_from": migrated_from,
        "depends_line": depends_text,
    }))
}

/// Keeps the fields the status needs from one raw pull request.
pub fn trim_pull(item: &Value) -> Value {
    let body = s(item, "body");
    let issues_line = body
        .lines()
        .find(|l| l.starts_with("Issues:"))
        .unwrap_or("");
    json!({
        "number": item["number"], "title": s(item, "title"), "url": s(item, "html_url"),
        "merged_at": s(item, "merged_at"), "merge_sha": s(item, "merge_commit_sha"),
        "issues_line": issues_line,
    })
}

/// Keeps the fields the status needs from one raw workflow run.
pub fn trim_run(item: &Value) -> Value {
    json!({"url": s(item, "html_url"), "head_sha": s(item, "head_sha"),
           "conclusion": s(item, "conclusion"), "created_at": s(item, "created_at")})
}

/// The parsed body of a reply with the headers later requests need.
struct Fetched {
    body: Value,
    etag: Option<String>,
    link: Option<String>,
}

/// One GET. A 304 returns `Ok(None)` and does not increment `stats.counted`.
fn api_get(
    client: &mut dyn ApiClient,
    stats: &mut RequestStats,
    path: &str,
    etag: Option<&str>,
) -> Result<Option<Fetched>, String> {
    let reply = client.get(path, etag)?;
    if let Some(remaining) = reply.rate_remaining {
        stats.rate_remaining = Some(remaining);
    }
    if reply.status == 304 {
        return Ok(None);
    }
    stats.counted += 1;
    if reply.status != 200 {
        return Err(format!(
            "GitHub API request for {path} failed (HTTP {})",
            reply.status
        ));
    }
    let body = if reply.body.is_empty() {
        json!(null)
    } else {
        serde_json::from_str(&reply.body)
            .map_err(|e| format!("GitHub API reply for {path}: {e}"))?
    };
    Ok(Some(Fetched {
        body,
        etag: reply.etag,
        link: reply.link,
    }))
}

fn json_array(value: &Value) -> Vec<Value> {
    value.as_array().cloned().unwrap_or_default()
}

/// A numbered `v*` tag. Rolling names such as `main-latest` are not releases.
fn numbered_release_tag(tag: &str) -> bool {
    tag.starts_with('v') && tag.len() > 1 && tag.as_bytes()[1].is_ascii_digit()
}

/// Keep a published numbered release. Drop drafts, pre-releases and rolling names.
fn numbered_release(release: &Value) -> bool {
    release["draft"].as_bool() != Some(true)
        && release["prerelease"].as_bool() != Some(true)
        && numbered_release_tag(s(release, "tag_name"))
}

fn load_snapshot(root: &Path) -> Result<Value, String> {
    let snapshot_path = root.join(SNAPSHOT_PATH);
    let text = std::fs::read_to_string(&snapshot_path)
        .map_err(|e| format!("{}: {e}", snapshot_path.display()))?;
    serde_json::from_str(&text).map_err(|e| format!("snapshot: {e}"))
}

fn record_issue_times(cache: &mut EtagCache, items: &[Value]) {
    for item in items {
        if let (Some(num), Some(updated)) = (item["number"].as_u64(), item["updated_at"].as_str()) {
            cache.issue_timestamps.insert(num, updated.to_string());
        }
    }
}

/// Most pages one list may take before the refresh fails.
const MAX_PAGES: usize = 100;

/// Splits a `Link` header into link-value strings. Commas inside `<...>` stay part of the URL.
fn link_header_entries(link: &str) -> Vec<&str> {
    let mut entries = Vec::new();
    let mut start = 0usize;
    let mut in_uri = false;
    for (i, byte) in link.bytes().enumerate() {
        match byte {
            b'<' => in_uri = true,
            b'>' => in_uri = false,
            b',' if !in_uri => {
                entries.push(link[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    if start < link.len() {
        entries.push(link[start..].trim());
    }
    entries.retain(|entry| !entry.is_empty());
    entries
}

/// The path of the `rel="next"` entry of a `Link` header, without the API host.
/// A next link to any other host is an error.
fn next_path(link: &str) -> Result<Option<String>, String> {
    for entry in link_header_entries(link) {
        let entry = entry.trim();
        let Some((target, params)) = entry.split_once(';') else {
            continue;
        };
        if !params.split(';').any(|p| p.trim() == "rel=\"next\"") {
            continue;
        }
        let url = target.trim().trim_start_matches('<').trim_end_matches('>');
        return url
            .strip_prefix("https://api.github.com/")
            .map(|path| Some(path.to_string()))
            .ok_or_else(|| format!("refused a next page link to another host: {url}"));
    }
    Ok(None)
}

/// Reads a list endpoint, 100 items a page, following `rel="next"`. Page 1 may send `etag`.
/// Pagination stops when the `Link` header has no `rel="next"`, not when a page has fewer than
/// 100 items. A list with more than [`MAX_PAGES`] pages is an error, never a short list.
fn api_pages(
    client: &mut dyn ApiClient,
    stats: &mut RequestStats,
    path: &str,
    etag: Option<&str>,
) -> Result<(Option<Vec<Value>>, Option<String>), String> {
    let separator = if path.contains('?') { "&" } else { "?" };
    let mut request = format!("{path}{separator}per_page=100");
    let mut all = Vec::new();
    let mut new_etag = None;
    for page in 0..MAX_PAGES {
        let page_etag = if page == 0 { etag } else { None };
        let Some(got) = api_get(client, stats, &request, page_etag)? else {
            if page == 0 {
                return Ok((None, etag.map(str::to_string)));
            }
            return Err(format!("GitHub API request for {request} returned 304"));
        };
        if page == 0 {
            new_etag = got.etag;
        }
        all.extend(json_array(&got.body));
        match got.link.as_deref().map(next_path).transpose()?.flatten() {
            Some(next) => request = next,
            None => return Ok((Some(all), new_etag)),
        }
    }
    Err(format!("{path} has more than {MAX_PAGES} pages"))
}

/// Fetches a fresh snapshot of the tracker. Needs the network; tests pass a fixture client.
///
/// # Rules
/// - Reads only `repo`. One request per 100 list items on a cold cache.
/// - Sends `If-None-Match` when the cache has an ETag. A 304 is not counted.
/// - After the first full pass, sends `since=<last generated_at>`.
/// - The cache never decides state: a missing cache still rebuilds from the API.
fn fetch_snapshot(
    client: &mut dyn ApiClient,
    repo: &str,
    fetched_at: &str,
    root: &Path,
) -> Result<(Value, RequestStats), String> {
    let mut stats = RequestStats::default();
    let cached_snap = if root.join(SNAPSHOT_PATH).is_file() {
        Some(load_snapshot(root)?)
    } else {
        None
    };
    let mut cache = EtagCache::load_paired(root, cached_snap.as_ref())?;

    let issues_path = format!("repos/{repo}/issues?state=all");
    let (issues_page, issues_etag) = api_pages(
        client,
        &mut stats,
        &issues_path,
        cache.issues_etag.as_deref(),
    )?;
    let mut issues = if let Some(items) = issues_page {
        record_issue_times(&mut cache, &items);
        cache.issues_etag = issues_etag.or(cache.issues_etag.clone());
        cache.last_full = Some(fetched_at.to_string());
        items
    } else {
        let mut merged = cached_snap
            .as_ref()
            .map(|snap| json_array(&snap["issues"]))
            .unwrap_or_default();
        if let Some(since_ts) = cache.since().map(str::to_string) {
            let since_path = format!("repos/{repo}/issues?state=all&since={since_ts}");
            if let (Some(items), _) = api_pages(client, &mut stats, &since_path, None)? {
                record_issue_times(&mut cache, &items);
                let trimmed: Vec<Value> = items.iter().filter_map(trim_issue).collect();
                merged = merge_issues(&merged, &trimmed)?;
                cache.last_incremental = Some(fetched_at.to_string());
            }
        }
        merged
    };
    if issues.iter().any(|i| i.get("html_url").is_some()) {
        issues = issues.iter().filter_map(trim_issue).collect();
    }

    let (pulls_page, pulls_etag) = api_pages(
        client,
        &mut stats,
        &format!("repos/{repo}/pulls?state=closed"),
        cache.pulls_etag.as_deref(),
    )?;
    let pulls = if let Some(items) = pulls_page {
        cache.pulls_etag = pulls_etag.or(cache.pulls_etag.clone());
        items.iter().map(trim_pull).collect::<Vec<_>>()
    } else {
        cached_snap
            .as_ref()
            .map(|snap| json_array(&snap["pulls"]))
            .unwrap_or_default()
    };

    let runs_path = format!(
        "repos/{repo}/actions/workflows/ci.yml/runs?branch=main&status=completed&per_page=100"
    );
    let runs = match api_get(client, &mut stats, &runs_path, cache.runs_etag.as_deref())? {
        Some(Fetched { body, etag, .. }) => {
            cache.runs_etag = etag.or(cache.runs_etag.clone());
            json_array(&body["workflow_runs"])
                .iter()
                .map(trim_run)
                .collect::<Vec<_>>()
        }
        None => cached_snap
            .as_ref()
            .map(|snap| json_array(&snap["runs"]))
            .unwrap_or_default(),
    };

    let releases = match api_get(
        client,
        &mut stats,
        &format!("repos/{repo}/releases?per_page=30"),
        cache.releases_etag.as_deref(),
    )? {
        Some(Fetched { body, etag, .. }) => {
            cache.releases_etag = etag.or(cache.releases_etag.clone());
            json_array(&body)
                .iter()
                .filter(|r| numbered_release(r))
                .map(|r| json!({"tag": s(r, "tag_name"), "published_at": s(r, "published_at")}))
                .collect::<Vec<_>>()
        }
        None => cached_snap
            .as_ref()
            .map(|snap| json_array(&snap["releases"]))
            .unwrap_or_default(),
    };

    let main_sha = match api_get(
        client,
        &mut stats,
        &format!("repos/{repo}/branches/main"),
        cache.main_etag.as_deref(),
    )? {
        Some(Fetched { body, etag, .. }) => {
            cache.main_etag = etag.or(cache.main_etag.clone());
            body["commit"]["sha"].as_str().unwrap_or("").to_string()
        }
        None => cached_snap
            .as_ref()
            .and_then(|snap| snap["main_sha"].as_str())
            .unwrap_or("")
            .to_string(),
    };

    cache.consecutive_failures = 0;
    cache.snapshot_fetched_at = Some(fetched_at.to_string());
    cache.save(root)?;
    Ok((
        json!({
            "repo": repo, "fetched_at": fetched_at, "api_requests": stats.counted,
            "rate_limit_remaining": stats.rate_remaining,
            "main_sha": main_sha,
            "issues": issues,
            "pulls": pulls,
            "runs": runs,
            "releases": releases,
        }),
        stats,
    ))
}

/// Merge incremental issue updates into the cached issues list.
fn merge_issues(cached: &[Value], updates: &[Value]) -> Result<Vec<Value>, String> {
    let mut by_number = BTreeMap::new();
    for issue in cached {
        if let Some(num) = issue["number"].as_u64() {
            by_number.insert(num, issue.clone());
        }
    }
    for update in updates {
        if let Some(num) = update["number"].as_u64() {
            by_number.insert(num, update.clone());
        }
    }
    Ok(by_number.into_values().collect())
}

/// Current UTC time as `YYYY-MM-DDTHH:MM:SSZ`, from `date`.
fn utc_now() -> String {
    Command::new("date")
        .args(["-u", "+%Y-%m-%dT%H:%M:%SZ"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .map(|t| t.trim().to_string())
        .unwrap_or_default()
}

/// Seconds since the Unix epoch for an ISO timestamp, or `None` if `date` cannot read it.
///
/// # Rules
/// - `text` is passed to `date -u -d`, so `now` and ISO timestamps both work.
fn epoch_secs(text: &str) -> Option<i64> {
    let out = Command::new("date")
        .args(["-u", "-d", text, "+%s"])
        .output()
        .ok()?
        .stdout;
    String::from_utf8(out).ok()?.trim().parse().ok()
}

/// Returns the age of a snapshot in days at the real current time, or None if unparseable.
fn snapshot_age_days(fetched_at: &str) -> Option<u64> {
    snapshot_age_days_at(fetched_at, epoch_secs("now")?)
}

/// True when status data is built from the recorded tracker fixture in tests or pull request CI.
fn recorded_fixture_snapshot(path: &Path) -> bool {
    path.components().any(|c| c.as_os_str() == "fixtures")
}

/// Returns the age of a snapshot in whole days at `now_secs`, or None if unparseable.
///
/// # Rules
/// - A snapshot dated after `now_secs` is 0 days old.
///
/// # Do not
/// - Read the clock here; callers pass the time so tests can fix it.
fn snapshot_age_days_at(fetched_at: &str, now_secs: i64) -> Option<u64> {
    let then_secs = epoch_secs(fetched_at)?;
    let age_secs = now_secs.saturating_sub(then_secs);
    if age_secs < 0 {
        return Some(0);
    }
    Some((age_secs / 86400) as u64)
}

/// Validates a document against the committed schema.
fn check_doc(root: &Path, doc: &Value) -> Result<(), String> {
    let schema_text = std::fs::read_to_string(root.join(SCHEMA_PATH))
        .map_err(|e| format!("{SCHEMA_PATH}: {e}"))?;
    let schema: Value =
        serde_json::from_str(&schema_text).map_err(|e| format!("{SCHEMA_PATH}: {e}"))?;
    let problems = status_schema::validate(&schema, doc);
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "status data does not match the schema:\n  {}",
            problems.join("\n  ")
        ))
    }
}

/// Checks that every `features.yaml` name appears as a feature title.
fn check_joins(root: &Path, doc: &Value) -> Result<(), String> {
    let yaml = std::fs::read_to_string(root.join(FEATURES_PATH))
        .map_err(|e| format!("{FEATURES_PATH}: {e}"))?;
    let titles: BTreeSet<String> = doc["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["title"].as_str().map(str::to_string))
        .collect();
    let mut missing = Vec::new();
    for entry in parse_features(&yaml) {
        if !titles.contains(&entry.name) {
            missing.push(entry.name);
        }
    }
    if !missing.is_empty() {
        return Err(format!(
            "status data is missing features.yaml joins: {}",
            missing.join(", ")
        ));
    }
    for line in check_feature_rules(&yaml, doc)? {
        eprintln!("warning: {line}");
    }
    Ok(())
}

/// Build-time rules for the features list and the generated status document.
///
/// # Rules
/// - Every entry lists at least one issue number in `issues:`.
/// - Issue references resolve like [`generate`], including old-tracker numbers from `migrated_from`.
/// - A missing snapshot row is an error; the recorded fixture check warns instead (see `source.recorded_fixture`).
/// - `claim: available` needs delivery state built or released.
/// - `maturity: beta` needs at least one linked non-epic issue; each must be built or released with `owner_tested`.
/// - `maturity: stable` needs feature state `released`.
/// - A built issue that no feature lists prints one warning line and does not fail.
pub fn check_feature_rules(features_yaml: &str, doc: &Value) -> Result<Vec<String>, String> {
    let mut resolver = Resolver {
        migrated: HashMap::new(),
        known: BTreeSet::new(),
        ambiguous_refs: 0,
        ambiguous_examples: BTreeSet::new(),
    };
    for issue in doc["issues"].as_array().into_iter().flatten() {
        let n = issue["number"].as_u64().unwrap_or(0);
        resolver.known.insert(n);
        if let Some(old) = issue["migrated_from"].as_u64() {
            resolver.migrated.insert(old, n);
        }
    }
    let by_id: BTreeMap<String, &Value> = doc["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["id"].as_str().map(|id| (id.to_string(), f)))
        .collect();
    let issue_row = |n: u64| -> Option<&Value> {
        doc["issues"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|i| i["number"].as_u64() == Some(n))
    };
    let recorded_fixture = doc
        .pointer("/source/recorded_fixture")
        .and_then(Value::as_bool)
        == Some(true);
    let mut errors = Vec::new();
    let mut warnings = Vec::new();
    for entry in parse_features(features_yaml) {
        let id = feature_id(&entry);
        if entry.issues.is_empty() {
            errors.push(format!("feature `{id}` lists no issues"));
        }
        for number in &entry.issues {
            if resolver.resolve(*number).is_none() {
                let msg = format!("feature `{id}` lists issue #{number} missing from snapshot");
                if recorded_fixture {
                    warnings.push(msg);
                } else {
                    errors.push(msg);
                }
            }
        }
        let state = by_id
            .get(&id)
            .and_then(|f| f["state"].as_str())
            .unwrap_or("unlinked");
        if entry.claim == "available" && state_rank(state) < state_rank("built") {
            errors.push(format!(
                "feature `{id}` claims available but state is {state}"
            ));
        }
        if entry.maturity == "beta" {
            let (resolved, missed) = resolver.resolve_feature(&entry);
            if missed > 0 {
                errors.push(format!(
                    "feature `{id}` lists {missed} issues that match no issue"
                ));
            }
            let linked: Vec<u64> = resolved
                .into_iter()
                .filter(|n| issue_row(*n).is_none_or(|row| !is_epic_issue(row)))
                .collect();
            if linked.is_empty() && missed == 0 {
                errors.push(format!(
                    "feature `{id}` is beta but lists no linked non-epic issues"
                ));
            }
            for number in linked {
                let Some(row) = issue_row(number) else {
                    errors.push(format!(
                        "feature `{id}` lists issue #{number} missing from snapshot"
                    ));
                    continue;
                };
                let state = row["state"].as_str().unwrap_or("");
                let owner_ok = row["owner_tested"].as_bool() == Some(true)
                    && state_rank(state) >= state_rank("built");
                if !owner_ok {
                    errors.push(format!(
                        "feature `{id}` is beta but issue #{number} is not owner-tested"
                    ));
                }
            }
        }
        if entry.maturity == "stable" && state != "released" {
            errors.push(format!(
                "feature `{id}` is stable but state is {state}, not released"
            ));
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    let mut listed_by_feature = BTreeSet::new();
    for feature in doc["features"].as_array().into_iter().flatten() {
        for n in feature["issues"].as_array().into_iter().flatten() {
            if let Some(num) = n.as_u64() {
                listed_by_feature.insert(num);
            }
        }
    }
    for issue in doc["issues"].as_array().into_iter().flatten() {
        let Some(number) = issue["number"].as_u64() else {
            continue;
        };
        let state = issue["state"].as_str().unwrap_or("");
        if state == "built" && !listed_by_feature.contains(&number) {
            warnings.push(format!(
                "built issue #{number} is not listed by any feature"
            ));
        }
    }
    Ok(warnings)
}

fn write_job_summary(stats: &RequestStats, warnings: usize, stale: bool) {
    let Ok(path) = std::env::var("GITHUB_STEP_SUMMARY") else {
        return;
    };
    if path.is_empty() {
        return;
    }
    let remaining = stats
        .rate_remaining
        .map(|n| n.to_string())
        .unwrap_or_else(|| "unknown".to_string());
    let body = format!(
        "### Status data\n\n- counted requests: {}\n- x-ratelimit-remaining: {remaining}\n- warnings: {warnings}\n- stale: {stale}\n",
        stats.counted
    );
    let _ = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .and_then(|mut file| {
            use std::io::Write;
            file.write_all(body.as_bytes())
        });
}

fn mark_status_stale(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Ok(());
    }
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut doc: Value = serde_json::from_str(&text).map_err(|e| format!("status: {e}"))?;
    doc["stale"] = json!(true);
    std::fs::write(path, render(&doc)?).map_err(|e| format!("{}: {e}", path.display()))
}

/// Overlay git merges, tags and the ROADMAP timeline onto a snapshot.
fn apply_git_evidence(root: &Path, snap: &mut Value) -> Result<(), String> {
    if !crate::status_git::is_git_repo(root) {
        return Ok(());
    }
    let empty = Vec::new();
    let snap_pulls = snap
        .get("pulls")
        .and_then(Value::as_array)
        .unwrap_or(&empty)
        .clone();
    let mut pulls = crate::status_git::pulls_from_git(root, &snap_pulls)?;
    let mut tags = crate::status_git::release_tags(root)?;
    tags.retain(|t| numbered_release_tag(s(t, "tag")));
    for pull in &mut pulls {
        let sha = s(pull, "merge_sha").to_string();
        let contained = tags.iter().any(|t| {
            t.get("tag")
                .and_then(Value::as_str)
                .map(|tag| crate::status_git::tag_contains(root, &sha, tag))
                .unwrap_or(false)
        });
        if let Some(obj) = pull.as_object_mut() {
            obj.insert("in_release".to_string(), json!(contained));
        }
    }
    if let Some(obj) = snap.as_object_mut() {
        obj.insert("pulls".to_string(), json!(pulls));
        obj.insert("releases".to_string(), json!(tags));
        obj.insert("git_release_tags".to_string(), json!(true));
        obj.insert(
            "timeline".to_string(),
            crate::status_git::roadmap_timeline(root)?,
        );
    }
    Ok(())
}

/// The subcommand: `status-data [--refresh] [--no-network] [--repo OWNER/NAME] [--snapshot FILE] [--out FILE] [--check FILE]`.
///
/// # Rules
/// - `--repo` overrides [`DEFAULT_REPO`].
/// - The old tracker is never read.
/// - Without `--refresh` nothing touches the network.
/// - `--refresh` fetches through `curl`.
/// - A failed refresh keeps the cached snapshot and marks output `stale`.
/// - `--no-network` refuses `--refresh` and reads git plus the cached snapshot.
/// - A snapshot with no CI runs proves nothing; no test fixture stands in for them.
/// - A second failure in a row on a snapshot older than 7 days exits non-zero.
/// - `--check FILE` validates the schema, the `features.yaml` joins, and [`check_feature_rules`].
pub fn run(args: &[String], root: &Path) -> Result<(), String> {
    run_with_client(args, root, &mut CurlApi)
}

fn run_with_client(args: &[String], root: &Path, client: &mut dyn ApiClient) -> Result<(), String> {
    let (mut refresh, mut no_network, mut repo, mut snapshot, mut out, mut check) =
        (false, false, DEFAULT_REPO.to_string(), None, None, None);
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match arg.as_str() {
            "--refresh" => refresh = true,
            "--no-network" => no_network = true,
            "--repo" => repo = value("--repo")?,
            "--snapshot" => snapshot = Some(value("--snapshot")?),
            "--out" => out = Some(value("--out")?),
            "--check" => check = Some(value("--check")?),
            other => {
                return Err(format!(
                    "unknown option {other}\nusage: cargo xtask status-data [--refresh] [--no-network] [--repo OWNER/NAME] [--snapshot FILE] [--out FILE] [--check FILE]"
                ));
            }
        }
    }
    if no_network && refresh {
        return Err("--no-network cannot be combined with --refresh".to_string());
    }
    if no_network {
        refresh = false;
    }
    if let Some(file) = check {
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{file}: {e}"))?;
        let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{file}: {e}"))?;
        check_doc(root, &doc)?;
        check_joins(root, &doc)?;
        println!("{file} matches {SCHEMA_PATH}");
        return Ok(());
    }
    let snapshot_path = root.join(snapshot.unwrap_or_else(|| SNAPSHOT_PATH.to_string()));
    let out_path = root.join(out.clone().unwrap_or_else(|| OUT_PATH.to_string()));
    let mut stale = false;
    let mut stats = RequestStats::default();
    let mut refresh_warning = None;
    if refresh {
        match fetch_snapshot(client, &repo, &utc_now(), root) {
            Ok((fresh, fresh_stats)) => {
                stats = fresh_stats;
                std::fs::write(&snapshot_path, render(&fresh)?)
                    .map_err(|e| format!("{}: {e}", snapshot_path.display()))?;
            }
            Err(e) if snapshot_path.is_file() => {
                let mut cache = EtagCache::load(root)?;
                cache.consecutive_failures = cache.consecutive_failures.saturating_add(1);
                cache.save(root)?;
                let cached = std::fs::read_to_string(&snapshot_path)
                    .map_err(|read_e| format!("{}: {read_e}", snapshot_path.display()))?;
                let cached_snap: Value = serde_json::from_str(&cached)
                    .map_err(|parse_e| format!("snapshot: {parse_e}"))?;
                let fetched_at = cached_snap["fetched_at"].as_str().unwrap_or("");
                let age_days = snapshot_age_days(fetched_at).unwrap_or(0);
                if cache.consecutive_failures >= 2 && age_days >= STALE_FAIL_DAYS {
                    write_job_summary(&stats, 1, true);
                    return Err(format!(
                        "refresh failed ({e}) twice in a row and cached snapshot is {age_days} days old (>= {STALE_FAIL_DAYS} days)"
                    ));
                }
                eprintln!("refresh failed ({e}); using the cached snapshot");
                refresh_warning = Some(format!("refresh failed ({e}); using the cached snapshot"));
                stale = true;
                let _ = mark_status_stale(&out_path);
            }
            Err(e) => {
                if out_path.is_file() {
                    mark_status_stale(&out_path)?;
                    write_job_summary(&stats, 1, true);
                    eprintln!("refresh failed ({e}); marked the last status.json stale");
                    return Ok(());
                }
                return Err(e);
            }
        }
    }
    let text = std::fs::read_to_string(&snapshot_path).map_err(|e| {
        format!(
            "{}: {e}; run `cargo xtask status-data --refresh` once",
            snapshot_path.display()
        )
    })?;
    let mut snap: Value = serde_json::from_str(&text).map_err(|e| format!("snapshot: {e}"))?;
    if stats.counted == 0 {
        stats.counted = snap["api_requests"].as_u64().unwrap_or(0);
    }
    if stats.rate_remaining.is_none() {
        stats.rate_remaining = snap["rate_limit_remaining"].as_u64();
    }
    apply_git_evidence(root, &mut snap)?;
    let read = |p: &str| std::fs::read_to_string(root.join(p)).map_err(|e| format!("{p}: {e}"));
    let mut doc = generate(
        &snap,
        &read(FEATURES_PATH)?,
        &read("ROADMAP.md")?,
        &scan_tests(root),
        stale,
    )?;
    if recorded_fixture_snapshot(&snapshot_path)
        && let Some(source) = doc.get_mut("source").and_then(Value::as_object_mut)
    {
        source.insert("recorded_fixture".into(), true.into());
    }
    if let Some(warning) = refresh_warning
        && let Some(list) = doc["warnings"].as_array_mut()
    {
        list.push(json!(warning));
    }
    check_doc(root, &doc)?;
    std::fs::write(&out_path, render(&doc)?).map_err(|e| format!("{}: {e}", out_path.display()))?;
    let warnings = doc["warnings"].as_array().map(Vec::len).unwrap_or(0);
    write_job_summary(&stats, warnings, stale);
    println!(
        "wrote {} ({} features, {} issues, {} warnings)",
        out_path.display(),
        doc["features"].as_array().map(Vec::len).unwrap_or(0),
        doc["issues"].as_array().map(Vec::len).unwrap_or(0),
        warnings
    );
    Ok(())
}

#[cfg(test)]
mod tests;
