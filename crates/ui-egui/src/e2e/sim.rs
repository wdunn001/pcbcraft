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

#[test]
#[ignore = "built in SIM-1-19, #487"]
fn a_newcomer_opens_the_impedance_plot_in_the_simulation_sheet() -> Result<(), String> {
    assert!(("not built yet: SIM-1-19").contains("SIM-1-19"));
    Err("not built yet: SIM-1-19".to_string())
}

#[test]
#[ignore = "built in SIM-1-20, #487"]
fn a_newcomer_reads_run_states_in_the_simulation_sheet() -> Result<(), String> {
    assert!(("not built yet: SIM-1-20").contains("SIM-1-20"));
    Err("not built yet: SIM-1-20".to_string())
}

#[test]
#[ignore = "built in SIM-1-21, #487"]
fn a_newcomer_adds_a_capacitor_from_the_simulation_sheet() -> Result<(), String> {
    assert!(("not built yet: SIM-1-21").contains("SIM-1-21"));
    Err("not built yet: SIM-1-21".to_string())
}
