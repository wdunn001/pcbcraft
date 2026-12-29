//! Persistence buffer placeholder.
//!
//! # Rules
//! - Grid dimensions are bounded by the caller.
//! - Fill-in accumulation returns `not built yet: SIM-3-13`.

/// One hit into the persistence grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PersistenceHit {
    /// Zero-based x index.
    pub x: usize,
    /// Zero-based y index.
    pub y: usize,
    /// Hit intensity contribution.
    pub intensity: f64,
}

/// Scope persistence accumulator.
#[derive(Clone, Debug, PartialEq)]
pub struct Persistence {
    /// Decay factor per frame.
    pub decay: f64,
    /// Grid width in columns.
    pub width: usize,
    /// Grid height in rows.
    pub height: usize,
    /// Flattened row-major grid.
    pub grid: Vec<f64>,
}

impl Persistence {
    /// Build one persistence buffer.
    pub fn new(decay: f64, width: usize, height: usize) -> Result<Self, String> {
        if !decay.is_finite() || !(0.0..=1.0).contains(&decay) {
            return Err("decay must be finite and in 0 to 1".to_string());
        }
        if width == 0 || height == 0 {
            return Err("persistence grid dimensions must be positive".to_string());
        }
        let size = width
            .checked_mul(height)
            .ok_or_else(|| "persistence grid is too large".to_string())?;
        Ok(Self {
            decay,
            width,
            height,
            grid: vec![0.0; size],
        })
    }

    /// Add one frame of hits into the persistence grid.
    pub fn accumulate(&mut self, hits: &[PersistenceHit]) -> Result<(), String> {
        let _ = hits;
        Err("not built yet: SIM-3-13".to_string())
    }
}
