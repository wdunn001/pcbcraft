//! Stories for time domain simulation. The engine command and its screen are not built yet.
use super::super::*;
use super::support::create_app;

#[test]
#[ignore = "built in SIM-1-17, #482"]
fn a_newcomer_runs_a_transient_and_sees_a_waveform_listed() -> Result<(), String> {
    let shared = pcbcraft_mcp::shared(pcbcraft_engine::Session::default());
    let mut app = create_app(shared, Preferences::default(), None, None);
    app.refresh();
    app.tab = Tab::Analyze;
    app.session
        .lock()
        .map_err(|e| e.to_string())?
        .execute("sim.tran", json!({"t_end": 1e-3, "step": 1e-5}), None)
        .map_err(|e| e.to_string())?;
    Err("no control runs a transient or lists its waveforms yet".to_string())
}
