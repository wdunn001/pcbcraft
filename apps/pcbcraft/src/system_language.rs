//! Display language hint for the text crate on Windows and macOS.
//!
//! Linux keeps `LC_*` and `LANG` first, so this module sets no hint there.
//!
//! # Dependencies
//! - crates/text/src/lib.rs
//!
//! # Do not
//! - Set a hint on Linux from here.

/// Stores the display language in the text crate when the platform returns a locale.
#[cfg(any(test, not(target_os = "linux")))]
pub fn apply_display_language_hint_from_platform_answer(locale: Option<&str>) {
    if let Some(hint) = pcbcraft_text::system_language_hint_from_platform(locale) {
        pcbcraft_text::set_system_language_hint(hint);
    }
}

/// Passes the operating system display language to the text crate when known.
pub fn apply_display_language_hint() {
    #[cfg(not(target_os = "linux"))]
    {
        let locale = sys_locale::get_locale();
        apply_display_language_hint_from_platform_answer(locale.as_deref());
    }
}

#[cfg(test)]
mod tests {
    use pcbcraft_text::{clear_system_language_hint, resolve_system_language};

    use super::apply_display_language_hint_from_platform_answer;

    #[test]
    fn a_platform_display_locale_sets_the_system_language_hint() {
        clear_system_language_hint();
        apply_display_language_hint_from_platform_answer(Some("de-DE"));
        assert_eq!(resolve_system_language(), "de");
    }

    #[test]
    fn a_missing_or_blank_platform_answer_sets_no_hint() {
        for answer in [None, Some("   ")] {
            clear_system_language_hint();
            let baseline = resolve_system_language();
            clear_system_language_hint();
            apply_display_language_hint_from_platform_answer(answer);
            assert_eq!(
                resolve_system_language(),
                baseline,
                "answer {answer:?} must not set a hint"
            );
        }
    }
}
