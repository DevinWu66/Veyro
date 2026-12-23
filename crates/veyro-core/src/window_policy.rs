//! Pure window-behavior policy shared by the desktop shell and its tests.

/// Whether a close request for `window_label` should hide the window instead of closing it.
///
/// Only the main window can minimize to the tray. Explicit application exits (for example the
/// tray's Quit action) bypass window close requests and always terminate the process.
pub fn should_minimize_to_tray(window_label: &str, minimize_to_tray: bool) -> bool {
    window_label == "main" && minimize_to_tray
}

#[cfg(test)]
mod tests {
    use super::should_minimize_to_tray;

    #[test]
    fn close_button_hides_only_when_preference_is_enabled() {
        assert!(should_minimize_to_tray("main", true));
        assert!(!should_minimize_to_tray("main", false));
        assert!(!should_minimize_to_tray("other", true));
    }
}
