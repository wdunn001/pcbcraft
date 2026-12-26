//! Story: a newcomer types a net class rise time in nanoseconds and the class still stores seconds.
//!
//! Context: issue #654.
use super::net_class_si::{board, open_tab, press};
use super::support::*;

#[test]
fn a_newcomer_types_a_rise_time_in_nanoseconds() -> Result<(), String> {
    let (ctx, mut app) = board();
    open_tab(&ctx, &mut app)?;
    press(&ctx, &mut app, "New class")?;
    press(&ctx, &mut app, "Set a limit")?;
    type_into(&ctx, &mut app, "spinbutton:Signal rise time", "2500")?;
    let rise = app.project.net_classes[0]
        .rise_time
        .ok_or("the rise time should be stored")?;
    assert!(
        (rise - 2.5e-6).abs() < 1e-12,
        "2500 ns is stored as {rise} s: {}",
        app.message
    );
    Ok(())
}
