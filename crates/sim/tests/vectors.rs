//! Recomputes the second method behind every row of `fixtures/transient_vectors.txt`.
//! Nothing here calls the engine, so it stays an independent check of it.

use std::collections::BTreeMap;
use std::f64::consts::PI;

const FIXTURE: &str = include_str!("fixtures/transient_vectors.txt");
const R: f64 = 1e3;
const C: f64 = 1e-6;
const L: f64 = 1e-3;
const V: f64 = 5.0;

/// Fourth order Runge Kutta over two states.
fn rk4(f: impl Fn([f64; 2]) -> [f64; 2], mut y: [f64; 2], h: f64, steps: usize) -> [f64; 2] {
    let add = |y: [f64; 2], k: [f64; 2], s: f64| [y[0] + s * k[0], y[1] + s * k[1]];
    for _ in 0..steps {
        let k1 = f(y);
        let k2 = f(add(y, k1, h / 2.0));
        let k3 = f(add(y, k2, h / 2.0));
        let k4 = f(add(y, k3, h));
        for (i, state) in y.iter_mut().enumerate() {
            *state += h / 6.0 * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
    }
    y
}

fn rc_rk4(t: f64) -> f64 {
    let tau = R * C;
    let h = tau / 1000.0;
    rk4(
        |y| [(V - y[0]) / tau, 0.0],
        [0.0; 2],
        h,
        (t / h).round() as usize,
    )[0]
}

fn backward_euler(h: f64) -> Result<f64, String> {
    let (ratio, steps) = (h / (R * C), (1e-3 / h).round() as i32);
    let mut v = 0.0;
    for _ in 0..steps {
        v = (v + ratio * V) / (1.0 + ratio);
    }
    let closed = V * (1.0 - (1.0 + ratio).powi(-steps));
    if (v - closed).abs() > 1e-9 {
        return Err(format!("recurrence {v} and power {closed} differ"));
    }
    Ok(v)
}

/// Trapezoidal RC with its first step taken as `halves` backward Euler steps of `h / halves`.
fn trapezoidal(h: f64, halves: usize) -> f64 {
    let g = 2.0 * C / h;
    let (mut v, mut i) = (0.0, 0.0);
    let start_g = C * halves as f64 / h;
    for _ in 0..halves {
        let next = (V / R + start_g * v) / (1.0 / R + start_g);
        i = start_g * (next - v);
        v = next;
    }
    for _ in 1..(1e-3 / h).round() as usize {
        let next = (V / R + g * v + i) / (1.0 / R + g);
        i = g * (next - v) - i;
        v = next;
    }
    v
}

fn lc(y: [f64; 2], ohms: f64) -> [f64; 2] {
    [y[1] / C, (-y[0] - ohms * y[1]) / L]
}

/// Time between the first and third zero crossing of a lossless LC.
fn lc_period() -> Result<f64, String> {
    let h = 1e-7;
    let mut y = [1.0, 0.0];
    let mut crossings = Vec::new();
    for k in 0..10_000 {
        let next = rk4(|y| lc(y, 0.0), y, h, 1);
        if y[0] * next[0] < 0.0 {
            crossings.push(k as f64 * h + h * y[0] / (y[0] - next[0]));
        }
        y = next;
    }
    match (crossings.first(), crossings.get(2)) {
        (Some(a), Some(b)) => Ok(b - a),
        _ => Err("too few zero crossings".to_string()),
    }
}

/// Counted multiply, add and divide operations of a dense LU factorization.
fn factor_operations(n: u64) -> u64 {
    (0..n).map(|col| (n - col - 1) * (1 + 2 * (n - col))).sum()
}

fn second_method(name: &str) -> Result<f64, String> {
    let exact = V * (1.0 - (-1e-3 / (R * C)).exp());
    Ok(match name {
        "rc_exact_1ms" => {
            let rk = rc_rk4(1e-3);
            if (rk - exact).abs() > 1e-9 {
                return Err(format!("Runge Kutta {rk} and closed form {exact} differ"));
            }
            rk
        }
        "rc_exact_5ms" => rc_rk4(5e-3),
        "be_10us_1ms" => backward_euler(1e-5)?,
        "be_10us_error" => exact - backward_euler(1e-5)?,
        "be_20us_error" => exact - backward_euler(2e-5)?,
        "trap_10us_power" => {
            let a: f64 = 1e-5 / (2.0 * R * C);
            V * (1.0 - ((1.0 - a) / (1.0 + a)).powi(100))
        }
        "trap_10us_whole_be_start" => trapezoidal(1e-5, 1),
        "trap_10us_engine" => trapezoidal(1e-5, 2),
        "trap_error_ratio" => (trapezoidal(2e-5, 2) - exact) / (trapezoidal(1e-5, 2) - exact),
        "cap_be_siemens" => C / 1e-3,
        "cap_trap_siemens" => 2.0 * C / 1e-3,
        "ind_be_siemens" => 1e-6 / L,
        "ind_trap_siemens" => 1e-6 / (2.0 * L),
        "lc_hertz" => 1.0 / lc_period()?,
        "lc_period" => lc_period()?,
        "lc_impedance" => (L / C).sqrt(),
        "rlc_alpha" => 1.0 / (2.0 * L),
        "rlc_envelope_2ms" => {
            let y = rk4(|y| lc(y, 1.0), [1.0, 0.0], 1e-7, 20_000);
            (y[0] * y[0] + L / C * y[1] * y[1]).sqrt()
        }
        "rlc_q" => (L / C).sqrt(),
        "sine_quarter" => (2.0 * PI * 1000.0 * 250e-6).sin(),
        "sine_half" => (2.0 * PI * 1000.0 * 500e-6).sin(),
        "pulse_midrise" => 3.3 * 5e-9 / 10e-9,
        "lu_factor_512" => factor_operations(512) as f64,
        "lu_solve_512" => 2.0 * 512.0 * 512.0,
        other => return Err(format!("no second method for {other}")),
    })
}

fn rows() -> Result<BTreeMap<String, [f64; 3]>, String> {
    let mut rows = BTreeMap::new();
    for line in FIXTURE.lines() {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split('|').map(str::trim).collect();
        let [name, planner, second, tolerance] = parts.as_slice() else {
            return Err(format!("bad row: {line}"));
        };
        let number = |t: &str| t.parse::<f64>().map_err(|e| format!("{line}: {e}"));
        rows.insert(
            (*name).to_string(),
            [number(planner)?, number(second)?, number(tolerance)?],
        );
    }
    Ok(rows)
}

#[test]
fn every_reference_value_agrees_with_its_second_method() -> Result<(), String> {
    let rows = rows()?;
    if rows.len() != 24 {
        return Err(format!("the fixture has {} rows, wanted 24", rows.len()));
    }
    for (name, [planner, recorded, tolerance]) in rows {
        let computed = second_method(&name)?;
        if (computed - recorded).abs() > 1e-9 * recorded.abs().max(1.0) {
            return Err(format!("{name}: recorded {recorded}, computed {computed}"));
        }
        if (planner - recorded).abs() > tolerance {
            return Err(format!(
                "{name}: planner {planner} and second method {recorded} differ by more than {tolerance}"
            ));
        }
    }
    Ok(())
}
