//! Issue #101: lower WebView2's memory on webviews the user is not looking at.
//!
//! WebView2 has an official hint for this, `ICoreWebView2_19::MemoryUsageTargetLevel`.
//! `LOW` makes the browser process trim its working set, but - unlike suspending
//! the page (`TrySuspend`) or unloading the account ("Sleep unused accounts") -
//! scripts and timers keep running, so WhatsApp Web still receives messages and
//! notifications. The level goes back to `NORMAL` when the view is visible again.
//!
//! Windows only; a no-op elsewhere. Visibility is tracked per webview against its
//! own parent window so inactive accounts, hidden Settings, hidden shell bars,
//! and hidden popup menus all drop to `LOW` while detached windows stay `NORMAL`.

#[cfg(any(windows, test))]
use std::collections::HashMap;

/// What to do after observing a webview's visibility.
#[cfg(any(windows, test))]
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Level {
    Normal,
    Low,
}

/// Tracks the level last applied per webview; yields updates only when changed.
#[cfg(any(windows, test))]
#[derive(Default)]
pub struct Tracker {
    applied: HashMap<String, Level>,
}

#[cfg(any(windows, test))]
impl Tracker {
    pub fn observe_many(&mut self, views: &[(String, bool)]) -> Vec<(String, Level)> {
        let mut alive = std::collections::HashSet::with_capacity(views.len());
        let mut updates = Vec::new();
        for (label, visible) in views {
            alive.insert(label.as_str());
            let wanted = if *visible { Level::Normal } else { Level::Low };
            match (self.applied.get(label).copied(), wanted) {
                // Webviews start at NORMAL: nothing to do until one is hidden.
                (None, Level::Normal) => {
                    self.applied.insert(label.clone(), wanted);
                }
                (Some(prev), w) if prev == w => {}
                _ => {
                    self.applied.insert(label.clone(), wanted);
                    updates.push((label.clone(), wanted));
                }
            }
        }
        self.applied
            .retain(|label, _| alive.contains(label.as_str()));
        updates
    }
}

#[cfg(any(windows, test))]
fn is_managed(label: &str) -> bool {
    label.starts_with("wa-")
        || label == "settings"
        || label.starts_with("shell-")
        || label == crate::mode_menu::LABEL
}

#[cfg(any(windows, test))]
fn view_visible(
    label: &str,
    parent: &str,
    parent_visible: bool,
    sessions_enabled: bool,
    panel_parent: Option<&str>,
    selected: Option<&str>,
) -> bool {
    if !parent_visible {
        return false;
    }
    if label == "settings" {
        return panel_parent == Some(parent);
    }
    if label.starts_with("wa-") {
        if sessions_enabled {
            return panel_parent != Some(parent) && selected == Some(label);
        }
        return true;
    }
    true
}

#[cfg(windows)]
pub fn start(app: &tauri::AppHandle) {
    use tauri::Manager;
    let app = app.clone();
    std::thread::spawn(move || {
        let mut tracker = Tracker::default();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(1500));
            let sessions_on = crate::sessions::enabled();
            let panel = crate::sessions::panel_parent(&app);
            let mut observed = Vec::new();
            for (label, view) in app.webviews() {
                if !is_managed(&label) {
                    continue;
                }
                let win = view.window();
                let parent = win.label();
                let parent_visible =
                    win.is_visible().unwrap_or(true) && !win.is_minimized().unwrap_or(false);
                let sel = if sessions_on && parent_visible && label.starts_with("wa-") {
                    crate::sessions::selected(&app, parent)
                } else {
                    None
                };
                let visible = view_visible(
                    &label,
                    parent,
                    parent_visible,
                    sessions_on,
                    panel.as_deref(),
                    sel.as_deref(),
                );
                observed.push((label, visible));
            }
            let updates = tracker.observe_many(&observed);
            if !updates.is_empty() {
                apply(&app, &updates);
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start(_app: &tauri::AppHandle) {}

/// Apply target memory levels to the changed webviews.
#[cfg(windows)]
fn apply(app: &tauri::AppHandle, updates: &[(String, Level)]) {
    use tauri::Manager;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;
    for (label, level) in updates {
        let Some(view) = app.get_webview(label) else {
            continue;
        };
        let target = match level {
            Level::Low => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
            Level::Normal => COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        };
        let _ = view.with_webview(move |platform| {
            // SAFETY: with_webview runs on the UI thread that owns the controller.
            unsafe {
                if let Ok(core) = platform.controller().CoreWebView2() {
                    if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                        let _ = core19.SetMemoryUsageTargetLevel(target);
                    }
                }
            }
        });
    }
    crate::dlog::log(&format!(
        "memory: updated {} webview target level(s)",
        updates.len()
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_are_applied_per_webview() {
        let mut t = Tracker::default();
        assert!(t.observe_many(&[("wa-a".into(), true)]).is_empty());
        assert!(t.observe_many(&[("wa-a".into(), true)]).is_empty());
        assert_eq!(
            t.observe_many(&[("wa-a".into(), false), ("wa-b".into(), true)]),
            vec![("wa-a".into(), Level::Low)]
        );
        assert!(t
            .observe_many(&[("wa-a".into(), false), ("wa-b".into(), true)])
            .is_empty());
        assert_eq!(
            t.observe_many(&[("wa-a".into(), true)]),
            vec![("wa-a".into(), Level::Normal)]
        );
        // Removed label starts fresh if re-created later.
        assert!(t
            .observe_many(&[("wa-a".into(), true), ("wa-b".into(), true)])
            .is_empty());
    }

    #[test]
    fn hidden_from_the_start_goes_low() {
        let mut t = Tracker::default();
        assert_eq!(
            t.observe_many(&[("settings".into(), false)]),
            vec![("settings".into(), Level::Low)]
        );
    }

    #[test]
    fn visibility_tracks_each_webview_and_its_own_window() {
        assert!(view_visible("wa-a", "main", true, true, None, Some("wa-a")));
        assert!(!view_visible(
            "wa-b",
            "main",
            true,
            true,
            None,
            Some("wa-a")
        ));
        assert!(!view_visible(
            "wa-a",
            "main",
            true,
            true,
            Some("main"),
            Some("wa-a")
        ));
        assert!(view_visible(
            "settings",
            "main",
            true,
            true,
            Some("main"),
            Some("wa-a")
        ));
        assert!(!view_visible("settings", "main", true, true, None, None));
        assert!(view_visible(
            "wa-c",
            "detached-c",
            true,
            true,
            None,
            Some("wa-c")
        ));
        assert!(is_managed("settings"));
        assert!(is_managed("shell-main"));
        assert!(is_managed(crate::mode_menu::LABEL));
    }
}
