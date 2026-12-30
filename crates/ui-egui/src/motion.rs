//! Reduced motion: the Settings choice and the operating system hint.
//!
//! Context: WCAG 2.2 asks that motion the user did not start can be turned off.
//! The app has no timed animation of its own; the motion is egui's fade and
//! collapse time (`animation_time`) and smoothed wheel scrolling, which makes
//! a zoom glide over several frames. Dragging is essential motion and stays.
//! Local rules: read the setting from `Preferences::reduced_motion` only.
use egui::Ui;
use std::cell::RefCell;

thread_local! {
    static REDUCED_MOTION_READER: RefCell<Option<fn() -> bool>> = const { RefCell::new(None) };
}

/// Restores the previous reader when dropped.
pub struct ReducedMotionReaderGuard {
    previous: Option<fn() -> bool>,
}

/// Install a reader for this thread. The browser entry point uses it for
/// `prefers-reduced-motion`; stories may set it instead of the native probes.
///
/// # Do not
/// Call from production except the browser entry point and tests.
pub fn set_reduced_motion_reader(reader: fn() -> bool) {
    REDUCED_MOTION_READER.with(|slot| {
        *slot.borrow_mut() = Some(reader);
    });
}

/// Drop a reader from [`set_reduced_motion_reader`] on this thread.
pub fn clear_reduced_motion_reader() {
    REDUCED_MOTION_READER.with(|slot| {
        *slot.borrow_mut() = None;
    });
}

/// Set the reader for this scope and restore the prior reader when the guard drops.
pub fn reduced_motion_reader_scope(reader: fn() -> bool) -> ReducedMotionReaderGuard {
    let previous = REDUCED_MOTION_READER.with(|slot| slot.borrow_mut().replace(reader));
    ReducedMotionReaderGuard { previous }
}

impl Drop for ReducedMotionReaderGuard {
    fn drop(&mut self) {
        REDUCED_MOTION_READER.with(|slot| {
            *slot.borrow_mut() = self.previous.take();
        });
    }
}

/// Whether the computer asks for less motion; false when it cannot be told.
///
/// Why: a first-time user who set the system to reduce motion should not have
/// to find the same switch again here.
///
/// # Rules
/// - Unknown is false. Native probes are skipped in unit tests; use
///   [`reduced_motion_reader_scope`] instead.
/// - When a reader is installed, it runs before native probes.
///
/// # Dependencies
/// - `crates/ui-egui/src/lib.rs` `Preferences::default` calls it once for a new profile.
///
/// # Do not
/// - Call it every frame; native paths may start a process.
pub(crate) fn os_prefers_reduced_motion() -> bool {
    if let Some(from_reader) = REDUCED_MOTION_READER.with(|slot| slot.borrow().map(|r| r())) {
        return from_reader;
    }
    native_prefers_reduced_motion()
}

#[cfg(all(target_os = "linux", not(test)))]
fn native_prefers_reduced_motion() -> bool {
    if let Ok(out) = std::process::Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "enable-animations"])
        .output()
    {
        return String::from_utf8_lossy(&out.stdout).trim() == "false";
    }
    false
}

#[cfg(all(target_os = "macos", not(test)))]
fn native_prefers_reduced_motion() -> bool {
    if let Ok(out) = std::process::Command::new("defaults")
        .args(["read", "com.apple.universalaccess", "reduceMotion"])
        .output()
    {
        return String::from_utf8_lossy(&out.stdout).trim() == "1";
    }
    false
}

#[cfg(all(target_os = "windows", not(test)))]
fn native_prefers_reduced_motion() -> bool {
    let Ok(out) = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Control Panel\Desktop",
            "/v",
            "UserPreferencesMask",
        ])
        .output()
    else {
        return false;
    };
    let text = String::from_utf8_lossy(&out.stdout);
    user_preferences_mask_bytes_from_reg_stdout(&text)
        .map(|bytes| user_preferences_mask_suggests_reduced_motion(&bytes))
        .unwrap_or(false)
}

/// Bytes of `UserPreferencesMask` from `reg query` stdout.
///
/// # Rules
/// - Missing hex after `REG_BINARY` is an error.
#[cfg(any(target_os = "windows", test))]
fn user_preferences_mask_bytes_from_reg_stdout(text: &str) -> Result<Vec<u8>, ()> {
    let hex = text
        .lines()
        .find_map(|line| line.split("REG_BINARY").nth(1))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or(())?;
    let compact: String = hex.chars().filter(|c| !c.is_whitespace()).collect();
    if !compact.len().is_multiple_of(2) {
        return Err(());
    }
    let bytes: Vec<u8> = compact
        .as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let s = std::str::from_utf8(pair).map_err(|_| ())?;
            u8::from_str_radix(s, 16).map_err(|_| ())
        })
        .collect::<Result<Vec<_>, _>>()?;
    if bytes.is_empty() {
        return Err(());
    }
    Ok(bytes)
}

/// True when the client-area animation bit of `UserPreferencesMask` is clear.
///
/// Why: Windows ties "Animate controls and elements inside windows" to bit 33
/// (byte four, mask `0x02`), not the menu-animation bit in byte zero.
///
/// # Rules
/// - Bit clear means less motion. Missing byte four is treated as animations off.
#[cfg(any(target_os = "windows", test))]
pub(crate) fn user_preferences_mask_suggests_reduced_motion(bytes: &[u8]) -> bool {
    bytes.get(4).is_some_and(|b| b & 0x02 == 0)
}

#[cfg(any(
    not(any(target_os = "linux", target_os = "macos", target_os = "windows")),
    test
))]
fn native_prefers_reduced_motion() -> bool {
    false
}

/// Points one wheel line is worth, egui's own default for `line_scroll_speed`.
const LINE_SCROLL_POINTS: f32 = 40.0;

/// The vertical wheel amount to zoom by this frame.
///
/// Why: egui spreads a wheel notch over several frames; with reduced motion the
/// whole notch lands in one frame, so a zoom step reaches its target at once.
///
/// # Rules
/// - Same units and sign as `smooth_scroll_delta`.
///
/// # Dependencies
/// - `crates/ui-egui/src/canvas.rs` board zoom.
/// - `crates/ui-egui/src/authoring.rs` library editor zoom.
///
/// # Do not
/// - Use it for dragging or panning; those follow the pointer anyway.
pub(crate) fn wheel_zoom_delta(ui: &Ui, reduced: bool) -> f32 {
    ui.input(|i| {
        if reduced {
            let page = i.content_rect().height();
            i.raw
                .events
                .iter()
                .map(|event| match event {
                    egui::Event::MouseWheel { unit, delta, .. } => match unit {
                        egui::MouseWheelUnit::Point => delta.y,
                        egui::MouseWheelUnit::Line => delta.y * LINE_SCROLL_POINTS,
                        egui::MouseWheelUnit::Page => delta.y * page,
                    },
                    _ => 0.0,
                })
                .sum()
        } else {
            i.smooth_scroll_delta.y
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{
        clear_reduced_motion_reader, reduced_motion_reader_scope,
        user_preferences_mask_bytes_from_reg_stdout, user_preferences_mask_suggests_reduced_motion,
    };
    use crate::Preferences;

    #[test]
    fn reduced_motion_survives_a_preferences_round_trip() -> Result<(), String> {
        clear_reduced_motion_reader();
        let mut prefs = Preferences::default();
        assert!(
            !prefs.reduced_motion,
            "default is off when the system is silent"
        );
        prefs.reduced_motion = true;
        let text = serde_json::to_string(&prefs).map_err(|e| e.to_string())?;
        let back: Preferences = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert!(back.reduced_motion);
        // A profile saved before the setting existed loads with it off.
        let mut value: serde_json::Value =
            serde_json::from_str(&text).map_err(|e| e.to_string())?;
        value
            .as_object_mut()
            .ok_or("not an object")?
            .remove("reduced_motion");
        let old: Preferences = serde_json::from_value(value).map_err(|e| e.to_string())?;
        assert!(!old.reduced_motion);
        Ok(())
    }

    #[test]
    fn a_new_profile_takes_the_reduced_motion_reader_answer() -> Result<(), String> {
        let _guard = reduced_motion_reader_scope(|| true);
        assert!(
            Preferences::default().reduced_motion,
            "a new profile should follow the reader when nothing is saved yet"
        );
        Ok(())
    }

    #[test]
    fn windows_follows_client_area_animation_not_menu_animation() -> Result<(), String> {
        let mut menu_on_client_off = vec![0_u8; 8];
        menu_on_client_off[0] = 0x02;
        assert!(
            user_preferences_mask_suggests_reduced_motion(&menu_on_client_off),
            "menu animation alone must not turn reduced motion off"
        );
        let mut menu_off_client_on = vec![0_u8; 8];
        menu_off_client_on[4] = 0x02;
        assert!(
            !user_preferences_mask_suggests_reduced_motion(&menu_off_client_on),
            "client area animation on must not ask for reduced motion"
        );
        let client_off = "    UserPreferencesMask    REG_BINARY    9E3E078000000000\n";
        let bytes = user_preferences_mask_bytes_from_reg_stdout(client_off)
            .map_err(|()| "contiguous reg hex should parse".to_string())?;
        assert!(
            user_preferences_mask_suggests_reduced_motion(&bytes),
            "byte four without client-area animation should ask for reduced motion"
        );
        let client_on = "    UserPreferencesMask    REG_BINARY    9E3E078012000000\n";
        let bytes = user_preferences_mask_bytes_from_reg_stdout(client_on)
            .map_err(|()| "contiguous reg hex should parse".to_string())?;
        assert!(
            !user_preferences_mask_suggests_reduced_motion(&bytes),
            "byte four with client-area animation must not ask for reduced motion"
        );
        Ok(())
    }

    #[test]
    fn a_saved_reduced_motion_choice_wins_over_the_reader() -> Result<(), String> {
        use crate::App;
        use crate::e2e::support::{frame, tap_id};
        use crate::preferences::TAB_APPEARANCE;
        use pcbcraft_engine::Session;
        use pcbcraft_mcp;

        let _guard = reduced_motion_reader_scope(|| true);
        let mut prefs = Preferences::default();
        assert!(prefs.reduced_motion);
        prefs.reduced_motion = false;
        let dir = std::env::temp_dir().join(format!("pcbcraft-motion-{}", std::process::id()));
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = dir.join("preferences.json");
        std::fs::write(
            &path,
            serde_json::to_string(&prefs).map_err(|e| e.to_string())?,
        )
        .map_err(|e| e.to_string())?;
        let text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
        let loaded: Preferences = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        assert!(
            !loaded.reduced_motion,
            "a profile read from disk must keep the saved checkbox, not the reader"
        );
        let shared = pcbcraft_mcp::shared(Session::default());
        let mut app = crate::e2e::support::create_app(shared, loaded, None, None);
        let ctx = egui::Context::default();
        assert!(!app.preferences.reduced_motion);
        app.open_preferences(TAB_APPEARANCE);
        frame(&ctx, &mut app, vec![], egui::Modifiers::NONE);
        tap_id(&ctx, &mut app, "button:Reset to defaults")?;
        assert!(
            app.preferences.reduced_motion,
            "resetting Appearance should follow the reader again"
        );
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }
}
