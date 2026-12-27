//! The last result of each kind of simulation run, with the hash of what produced it.
//!
//! # Rules
//! - A result is keyed by [`input_hash`] of the netlist text and the run settings.
//! - At most one entry per [`RunKind`]; the cache holds no clock and no file.
//! - Filled and read by `sim.tran`; wired into the session in #483.
//!
//! # Dependencies
//! - crates/library/src/cad_cache.rs `content_hash`
//! - crates/sim/src/wave.rs
//!
//! # Do not
//! - Do not keep a result as current after its inputs changed.
use pcbcraft_library::cad_cache::content_hash;
use pcbcraft_sim::WaveSet;

/// The kinds of run the cache keeps apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    /// Operating point.
    Dc,
    /// Transient.
    Tran,
}

/// What a kept run can be shown as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunState {
    /// The result matches the design.
    Done,
    /// The design or the settings changed since the result was made.
    Stale,
    /// The run cannot start until parts have simulation models.
    NeedsModel,
    /// The run has started and has no result yet.
    Running,
}

#[derive(Clone, Debug)]
struct Entry {
    kind: RunKind,
    hash: String,
    state: RunState,
    waves: WaveSet,
}

/// Hashes the netlist text and the settings text of one run.
pub fn input_hash(netlist: &str, settings: &str) -> String {
    // The length keeps the two texts from running into each other.
    content_hash(format!("{}:{netlist}{settings}", netlist.len()).as_bytes())
}

/// The kept results.
#[derive(Clone, Debug, Default)]
pub struct SimCache {
    entries: Vec<Entry>,
}

impl SimCache {
    fn entry(&self, kind: RunKind) -> Option<&Entry> {
        self.entries.iter().find(|e| e.kind == kind)
    }

    fn set(&mut self, kind: RunKind, hash: &str, state: RunState, waves: WaveSet) {
        self.entries.retain(|e| e.kind != kind);
        self.entries.push(Entry {
            kind,
            hash: hash.to_string(),
            state,
            waves,
        });
    }

    /// Records that a run of these inputs has started.
    pub fn start(&mut self, kind: RunKind, hash: &str) {
        self.set(kind, hash, RunState::Running, WaveSet::default());
    }

    /// Keeps the result of a run.
    pub fn finish(&mut self, kind: RunKind, hash: &str, waves: WaveSet) {
        self.set(kind, hash, RunState::Done, waves);
    }

    /// Records that the run could not start for want of models.
    pub fn needs_model(&mut self, kind: RunKind, hash: &str) {
        self.set(kind, hash, RunState::NeedsModel, WaveSet::default());
    }

    /// The input hash of the kept run.
    pub fn hash(&self, kind: RunKind) -> Option<&str> {
        self.entry(kind).map(|e| e.hash.as_str())
    }

    /// The waveforms of the kept run.
    pub fn waves(&self, kind: RunKind) -> Option<&WaveSet> {
        self.entry(kind).map(|e| &e.waves)
    }

    /// Compares the kept run with the hash of the inputs as they are now.
    ///
    /// # Rules
    /// - A `Done` entry with a different hash becomes `Stale`; the waveforms are kept.
    /// - A `Stale` entry whose hash matches again becomes `Done`.
    /// - `Running` and `NeedsModel` are left alone, and so is a kind with no entry.
    pub fn mark_stale(&mut self, kind: RunKind, current: &str) -> Result<(), String> {
        let _ = (kind, current);
        Err("not built yet: SIM-0-13 (#483)".to_string())
    }

    /// The state of the kept run, or nothing when this kind has never run.
    pub fn state(&self, kind: RunKind) -> Result<Option<RunState>, String> {
        let _ = self.entry(kind).map(|e| e.state);
        Err("not built yet: SIM-0-13 (#483)".to_string())
    }
}
