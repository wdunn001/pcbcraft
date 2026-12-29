//! Scope frame acceptance skeletons for SIM-3-02 through SIM-3-13.

use pcbcraft_sim::{
    Cursor, MathExpr, Persistence, PersistenceHit, ScopeChannel, Timebase, Trigger, TriggerMode,
    TriggerSlope, Window, ac_couple, cursor_delta, decimate, fft, find_pulse_width_triggers,
    find_triggers, math_channel, overshoot, rise_time, rms, spectrum_dbv, vpp, window_coeffs,
    window_gain,
};

fn ch() -> ScopeChannel {
    ScopeChannel {
        index: 0,
        enabled: true,
        volts_per_div: 0.5,
        offset_volts: 0.0,
        coupling: pcbcraft_sim::scope::channel::Coupling::Dc,
    }
}

fn trigger() -> Trigger {
    Trigger {
        mode: TriggerMode::Normal,
        level_volts: 0.0,
        slope: TriggerSlope::Rising,
        holdoff_s: 0.0,
    }
}

#[test]
#[ignore = "built in SIM-3-02, #525"]
fn vertical_scale_hand_values() -> Result<(), String> {
    ch().to_screen(1.5)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-02, #525"]
fn ac_coupling_removes_mean() -> Result<(), String> {
    ac_couple(&[1.0, 2.0, 3.0])?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-02, #525"]
fn channel_limit_four() -> Result<(), String> {
    let mut over = ch();
    over.index = 4;
    over.to_screen(0.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-03, #526"]
fn decimate_keeps_glitch() -> Result<(), String> {
    decimate(&[0.0, 0.0, 3.3, 0.0, 0.0], 3)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-03, #526"]
fn decimate_output_bound() -> Result<(), String> {
    decimate(&[0.0, 1.0], 1001)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-03, #526"]
fn timebase_list_1_2_5() -> Result<(), String> {
    Timebase {
        seconds_per_div: 1e-3,
        visible_columns: 1000,
        sample_count: 1024,
    }
    .validate()?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-04, #527"]
fn edge_trigger_sine_zero_crossings() -> Result<(), String> {
    find_triggers(&[0.0, 1.0, -1.0, 1.0], 1_000_000.0, trigger())?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-04, #527"]
fn holdoff_skips_close_edges() -> Result<(), String> {
    let mut cfg = trigger();
    cfg.holdoff_s = 1e-3;
    find_triggers(&[0.0, 1.0, -1.0, 1.0], 1_000_000.0, cfg)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-04, #527"]
fn single_mode_one_trigger() -> Result<(), String> {
    let mut cfg = trigger();
    cfg.mode = TriggerMode::Single;
    find_triggers(&[0.0, 1.0, -1.0, 1.0], 1_000_000.0, cfg)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-05, #528"]
fn pulse_width_less_than() -> Result<(), String> {
    find_pulse_width_triggers(&[0.0, 1.0, 1.0, 0.0], 1_000_000.0, trigger(), 1e-6, 1e-7)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-05, #528"]
fn pulse_width_equal_with_tolerance() -> Result<(), String> {
    find_pulse_width_triggers(&[0.0, 1.0, 1.0, 0.0], 1_000_000.0, trigger(), 2e-6, 1e-6)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-06, #529"]
fn cursor_delta_hand_values() -> Result<(), String> {
    cursor_delta(Cursor {
        t0_s: 0.0,
        t1_s: 1e-3,
        v0: 1.0,
        v1: 3.0,
    })?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-06, #529"]
fn cursor_refuses_equal_x_for_frequency() -> Result<(), String> {
    cursor_delta(Cursor {
        t0_s: 1e-3,
        t1_s: 1e-3,
        v0: 1.0,
        v1: 1.0,
    })?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-07, #530"]
fn amplitude_square_wave() -> Result<(), String> {
    vpp(&[0.0, 3.3, 0.0, 3.3])?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-07, #530"]
fn amplitude_sine_rms() -> Result<(), String> {
    rms(&[0.0, 1.0, 0.0, -1.0])?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-08, #531"]
fn timing_square_wave() -> Result<(), String> {
    rise_time(&[0.0, 0.5, 1.0], 1_000_000.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-08, #531"]
fn rise_time_first_order_2p197_tau() -> Result<(), String> {
    rise_time(&[0.0, 0.1, 0.9, 1.0], 1_000_000.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-08, #531"]
fn overshoot_hand_case() -> Result<(), String> {
    overshoot(&[0.0, 1.2, 1.0])?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-09, #532"]
fn math_diff_can_dominant_two_volts() -> Result<(), String> {
    math_channel(&[vec![3.5, 3.5], vec![1.5, 1.5]], &MathExpr::Diff(0, 1))?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-09, #532"]
fn math_divide_guard() -> Result<(), String> {
    math_channel(
        &[vec![1.0, 2.0], vec![0.0, 0.0]],
        &MathExpr::Div(
            Box::new(MathExpr::Channel(0)),
            Box::new(MathExpr::Channel(1)),
        ),
    )?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-10, #533"]
fn fft_bin_center_sine() -> Result<(), String> {
    fft(&[0.0, 1.0, 0.0, -1.0], 1_000_000.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-10, #533"]
fn fft_refuses_non_power_of_two() -> Result<(), String> {
    fft(&[0.0, 1.0, 0.0], 1_000_000.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-10, #533"]
fn fft_parseval_energy() -> Result<(), String> {
    fft(&[1.0, 0.0, -1.0, 0.0], 1_000_000.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-11, #534"]
fn window_gains_hand_values() -> Result<(), String> {
    let coeffs = window_coeffs(Window::Hann, 16)?;
    window_gain(&coeffs)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-11, #534"]
fn hann_amplitude_correction() -> Result<(), String> {
    let coeffs = window_coeffs(Window::Hann, 32)?;
    window_gain(&coeffs)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-12, #535"]
fn spectrum_dbv_hand_values() -> Result<(), String> {
    spectrum_dbv(1.0)?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-13, #536"]
fn persistence_decay_hand_values() -> Result<(), String> {
    let mut persistence = Persistence::new(0.95, 16, 16)?;
    persistence.accumulate(&[PersistenceHit {
        x: 4,
        y: 7,
        intensity: 1.0,
    }])?;
    Ok(())
}

#[test]
#[ignore = "built in SIM-3-13, #536"]
fn persistence_bounds_grid_size() -> Result<(), String> {
    let mut persistence = Persistence::new(0.95, 1000, 1000)?;
    persistence.accumulate(&[])?;
    Ok(())
}
