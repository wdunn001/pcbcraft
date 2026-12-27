//! The simulation result cache, built in SIM-0-13.

use pcbcraft_engine::sim_cache::{RunKind, RunState, SimCache, input_hash};
use pcbcraft_sim::WaveSet;

#[test]
#[ignore = "built in SIM-0-13, #483"]
fn cache_marks_stale_on_value_change() -> Result<(), String> {
    let before = input_hash("R1 1 0 1000", "tran 1e-5 1e-3");
    let after = input_hash("R1 1 0 2000", "tran 1e-5 1e-3");
    let mut cache = SimCache::default();
    assert_eq!(cache.state(RunKind::Tran)?, None);
    cache.finish(RunKind::Tran, &before, WaveSet::default());
    cache.mark_stale(RunKind::Tran, &after)?;
    assert_eq!(cache.state(RunKind::Tran)?, Some(RunState::Stale));
    cache.mark_stale(RunKind::Tran, &before)?;
    assert_eq!(cache.state(RunKind::Tran)?, Some(RunState::Done));
    cache.finish(RunKind::Tran, &after, WaveSet::default());
    assert_eq!(cache.state(RunKind::Tran)?, Some(RunState::Done));
    assert_eq!(cache.hash(RunKind::Tran), Some(after.as_str()));
    assert_ne!(before, after);
    Ok(())
}

#[test]
#[ignore = "built in SIM-0-13, #483"]
fn cache_same_inputs_same_hash() -> Result<(), String> {
    let hash = input_hash("R1 1 0 1000", "tran");
    assert_eq!(hash, input_hash("R1 1 0 1000", "tran"));
    assert_ne!(hash, input_hash("R1 1 0 100", "0tran"));
    let mut cache = SimCache::default();
    cache.finish(RunKind::Dc, &hash, WaveSet::default());
    cache.mark_stale(RunKind::Dc, &hash)?;
    assert_eq!(cache.state(RunKind::Dc)?, Some(RunState::Done));
    Ok(())
}
