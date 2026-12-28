use crate::i18n::{tr, trf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};

/// Runtime lock state. `unlocked == false` means the app is locked.
pub struct LockState {
    pub unlocked: Mutex<bool>,
    /// Labels of windows hidden by `lock_now`, to re-show on `unlock`.
    pub hidden: Mutex<Vec<String>>,
    prompt_requested: AtomicBool,
    lock_focused: AtomicBool,
}

impl LockState {
    pub fn new(unlocked: bool) -> Self {
        Self {
            unlocked: Mutex::new(unlocked),
            hidden: Mutex::new(Vec::new()),
            prompt_requested: AtomicBool::new(false),
            lock_focused: AtomicBool::new(false),
        }
    }
}

/// Lock a mutex, recovering the data if another thread panicked while holding
/// it. Release builds use `panic = "abort"`, so a poisoned lock must never turn
/// into a second crash.
pub fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Delay after `failures` consecutive wrong passwords: free for the first
/// three, then 2s doubling up to a minute.
pub fn throttle_delay(failures: u32) -> Duration {
    if failures < 3 {
        return Duration::ZERO;
    }
    Duration::from_secs((1u64 << (failures - 2).min(6)).min(60))
}

/// Brute-force limiter for the lock screen. Lives in memory only: restarting the
/// app resets it, which still leaves each attempt costing an Argon2 hash.
#[derive(Default)]
pub struct UnlockThrottle {
    failures: u32,
    blocked_until: Option<Instant>,
}

impl UnlockThrottle {
    /// `Err(seconds_left)` while attempts are blocked.
    pub fn check(&self, now: Instant) -> Result<(), u64> {
        match self.blocked_until {
            Some(t) if t > now => Err((t - now).as_secs() + 1),
            _ => Ok(()),
        }
    }

    pub fn record_failure(&mut self, now: Instant) {
        self.failures = self.failures.saturating_add(1);
        let d = throttle_delay(self.failures);
        self.blocked_until = (!d.is_zero()).then(|| now + d);
    }

    pub fn record_success(&mut self) {
        *self = Self::default();
    }
}

pub static THROTTLE: Mutex<Option<UnlockThrottle>> = Mutex::new(None);
pub static UNLOCK_GATE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

pub const MIN_PASSWORD_LEN: usize = 6;

/// Shared validation for choosing a new app-lock password.
pub fn validate_new_password(new: &str, confirm: &str) -> Result<(), String> {
    if new != confirm {
        return Err(tr("As senhas não coincidem.").into());
    }
    if new.chars().count() < MIN_PASSWORD_LEN {
        return Err(trf(
            "A senha deve ter pelo menos {0} caracteres.",
            &[&MIN_PASSWORD_LEN],
        ));
    }
    Ok(())
}

/// Whether a window label should be hidden behind the lock screen. Pure, unit-tested.
/// The lock window itself is never hidden; everything user-facing (`wa-*` + settings) is.
pub fn should_hide(label: &str) -> bool {
    label != "lock"
        && (label.starts_with("wa-")
            || label == "settings"
            || label == "preview"
            || label == "main"
            || label.starts_with("detached-")
            || label.starts_with("callpopup-")
            || label == crate::extensions::OPTIONS_LABEL)
}

/// Pure predicate behind the lock-window IPC guard.
pub fn is_lock_label(label: &str) -> bool {
    label == "lock"
}

pub fn is_lock_window(window: &tauri::Webview) -> bool {
    is_lock_label(window.label()) && crate::integration::trusted_local(window)
}

/// Read the current unlocked flag. Defaults to `true` (unlocked) when the state is
/// not yet managed, so nothing is accidentally gated before setup runs.
pub fn is_unlocked(app: &AppHandle) -> bool {
    app.try_state::<LockState>()
        .map(|s| *guard(&s.unlocked))
        .unwrap_or(true)
}

/// IPC guard for sensitive commands.
pub fn require_unlocked(app: &AppHandle) -> Result<(), String> {
    if is_unlocked(app) {
        Ok(())
    } else {
        Err("locked".into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LockTrigger {
    /// Manual lock from top bar, rail, tray menu, or settings (`lock_now`).
    Manual,
    /// Close/hide to tray with lock-on-hide enabled (`lock_on_hide`).
    Hide,
    /// Idle auto-lock timeout (`lock_on_idle`).
    Idle,
}

/// Locking always hides every user-facing window straight into the tray without
/// leaving a floating `App locked` window on screen. Re-opening the app (tray,
/// global shortcut, launcher, or notification) calls `show_lock_window`.
fn should_prompt_on_lock(_trigger: LockTrigger) -> bool {
    false
}

/// Lock the app: mark locked and hide every user-facing window straight to the
/// tray (recording which were visible so unlock restores them).
pub fn lock_now(app: &AppHandle) {
    lock_with_trigger(app, LockTrigger::Manual);
}
pub fn lock_on_hide(app: &AppHandle) {
    lock_with_trigger(app, LockTrigger::Hide);
}
pub fn lock_on_idle(app: &AppHandle) {
    lock_with_trigger(app, LockTrigger::Idle);
}
fn lock_with_trigger(app: &AppHandle, trigger: LockTrigger) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || lock_on_main(&handle, trigger));
}
fn lock_on_main(app: &AppHandle, trigger: LockTrigger) {
    let state = match app.try_state::<LockState>() {
        Some(s) => s,
        None => return, // not yet set up — bail
    };
    if !should_prompt_on_lock(trigger) {
        state.prompt_requested.store(false, Ordering::SeqCst);
        state.lock_focused.store(false, Ordering::SeqCst);
        if let Some(w) = app.get_window("lock") {
            let _ = w.hide();
        }
    }
    // Idempotent: if already locked, do NOT re-hide windows or clobber the
    // recorded `hidden` list (which unlock restores).
    {
        // Test-and-set under one guard so two racing callers cannot both hide.
        let mut unlocked = guard(&state.unlocked);
        if !*unlocked {
            drop(unlocked);
            if should_prompt_on_lock(trigger) {
                show_lock_window(app);
            }
            return;
        }
        *unlocked = false;
    }
    crate::notify::on_lock(app);
    crate::mode_menu::close(app, false);
    crate::integration::broadcast(app);
    let front = crate::sessions::window_of_active(app);
    let mut hidden = Vec::new();
    for (label, w) in app.windows() {
        if should_hide(&label) && w.is_visible().unwrap_or(false) {
            let _ = w.hide();
            if crate::sessions::enabled() {
                crate::sessions::layout(app, &label);
            }
            hidden.push(label);
        }
    }
    front_last(&mut hidden, front.as_deref());
    *guard(&state.hidden) = hidden;
    if should_prompt_on_lock(trigger) {
        show_lock_window(app);
    }
}

/// Puts `front` at the end, keeping the other windows in their order. Unlocking
/// shows the windows in this order and gives the focus to the last one only.
fn front_last(hidden: &mut [String], front: Option<&str>) {
    hidden.sort_by_key(|label| Some(label.as_str()) == front);
}

/// Unlock the app: mark unlocked, destroy the lock window, and restore the windows
/// that were visible when we locked (or fall back to the active account). In
/// menu-bar mode a dismissed panel was never visible, so unlocking leaves the
/// app in its normal state: no window, the menu bar waits for the tray.
pub fn unlock(app: &AppHandle) {
    // Password IPC may execute inside this very WebView's callback. Always
    // return from that callback before destroying its WebView2 controller.
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let ui = handle.clone();
        let _ = handle.run_on_main_thread(move || unlock_on_main(&ui));
    });
}

fn unlock_on_main(app: &AppHandle) {
    let state = match app.try_state::<LockState>() {
        Some(s) => s,
        None => return, // not yet set up — bail
    };
    state.prompt_requested.store(false, Ordering::SeqCst);
    state.lock_focused.store(false, Ordering::SeqCst);
    crate::notify::on_unlock(app);
    *guard(&state.unlocked) = true;
    if let Some(w) = app.get_webview_window("lock") {
        let _ = w.destroy();
    }
    let mut hidden = std::mem::take(&mut *guard(&state.hidden));
    // An account asked for while locked (a notification, the tray) wins over the
    // one that was in use.
    let asked = crate::sessions::window_of_pending(app);
    if asked.is_some() {
        front_last(&mut hidden, asked.as_deref());
    }
    if hidden.is_empty() {
        // A dismissed menu-bar panel (or a launch straight into locked
        // menu-bar mode) must not pop open on unlock; the tray icon is the
        // app's entry point there.
        #[cfg(target_os = "macos")]
        if crate::menubar::enabled(app) {
            return;
        }
        crate::window::show_active(app);
    } else {
        let last = hidden.len() - 1;
        for (i, label) in hidden.into_iter().enumerate() {
            // A menu-bar window goes back to how it was: presented panel or dismissed.
            #[cfg(target_os = "macos")]
            if crate::menubar::restore_after_lock(app, &label) {
                continue;
            }
            if let Some(w) = app.get_window(&label) {
                let _ = w.show();
                let _ = w.unminimize();
                if crate::sessions::enabled() {
                    crate::sessions::layout(app, &label);
                }
                // Each focused window makes its account the active one, and the
                // event arrives after `restore_pending`: focus just one, and none
                // when `restore_pending` is about to do it.
                if i == last && asked.is_none() {
                    let _ = w.set_focus();
                }
            }
        }
    }
    if crate::sessions::enabled() {
        crate::sessions::restore_pending(app);
    }
    crate::integration::broadcast(app);
}

/// Create-or-show the dedicated lock window. `content_protected` blocks screen
/// capture of the lock screen; `prevent_close` while locked stops the X from
/// relaunching into an unlocked state.
pub fn show_lock_window(app: &AppHandle) {
    if let Some(state) = app.try_state::<LockState>() {
        state.prompt_requested.store(true, Ordering::SeqCst);
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        static CREATE: Mutex<()> = Mutex::new(());
        let _guard = CREATE.lock().unwrap_or_else(|e| e.into_inner());
        if !is_unlocked(&app)
            && app
                .state::<LockState>()
                .prompt_requested
                .load(Ordering::SeqCst)
        {
            show_lock_window_inner(&app);
        }
    });
}

fn should_focus_lock_prompt(unlocked: bool, prompt_requested: bool) -> bool {
    !unlocked && prompt_requested
}

fn should_request_webview_focus(
    unlocked: bool,
    prompt_requested: bool,
    lock_focused: bool,
) -> bool {
    should_focus_lock_prompt(unlocked, prompt_requested) && !lock_focused
}

/// Re-assert OS foreground focus, WebView2 controller focus (`MoveFocus`),
/// and DOM input focus when the lock screen is actively prompted.
pub fn focus_lock_if_prompted(app: &AppHandle) {
    let prompted = app
        .try_state::<LockState>()
        .is_some_and(|s| s.prompt_requested.load(Ordering::SeqCst));
    if !should_focus_lock_prompt(is_unlocked(app), prompted) {
        return;
    }
    focus_lock_on_main(app);
}

fn focus_lock_on_main(app: &AppHandle) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let prompted = handle
            .try_state::<LockState>()
            .is_some_and(|s| s.prompt_requested.load(Ordering::SeqCst));
        if !should_focus_lock_prompt(is_unlocked(&handle), prompted) {
            return;
        }
        if let Some(w) = handle.get_webview_window("lock") {
            #[cfg(windows)]
            apply_windows_lock_chrome(&w.as_ref().window());
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            #[cfg(windows)]
            {
                let h = handle.clone();
                let _ = w.with_webview(move |webview| {
                    let (prompted, focused) = h
                        .try_state::<LockState>()
                        .map(|s| {
                            (
                                s.prompt_requested.load(Ordering::SeqCst),
                                s.lock_focused.load(Ordering::SeqCst),
                            )
                        })
                        .unwrap_or((false, false));
                    if should_request_webview_focus(is_unlocked(&h), prompted, focused) {
                        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
                        // SAFETY: `with_webview` runs on the UI thread that owns the controller.
                        let _ = unsafe {
                            webview
                                .controller()
                                .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC)
                        };
                    }
                });
            }
            #[cfg(not(windows))]
            {
                let focused = handle
                    .try_state::<LockState>()
                    .is_some_and(|s| s.lock_focused.load(Ordering::SeqCst));
                if should_request_webview_focus(is_unlocked(&handle), prompted, focused) {
                    let wv: &tauri::Webview = w.as_ref();
                    let _ = wv.set_focus();
                }
            }
            let _ = w.eval("window.__zephFocusLock&&window.__zephFocusLock(true)");
        }
    });
}

fn show_lock_window_inner(app: &AppHandle) {
    if app.get_webview_window("lock").is_some() {
        focus_lock_on_main(app);
        return;
    }
    if let Some(state) = app.try_state::<LockState>() {
        state.lock_focused.store(false, Ordering::SeqCst);
    }
    #[cfg(windows)]
    let Ok(management) = app.path().app_data_dir().map(|d| d.join("management")) else {
        crate::dlog::log("lock: no data folder for the lock screen");
        return;
    };
    let builder = WebviewWindowBuilder::new(app, "lock", WebviewUrl::App("lock.html".into()))
        .initialization_script(crate::i18n::init_script())
        .initialization_script(crate::theme::init_script())
        .initialization_script(crate::look::init_script(app))
        .title(tr("Zeph — Bloqueado"))
        .inner_size(388.0, 452.0)
        .resizable(false)
        .decorations(false)
        .always_on_top(true)
        .content_protected(true)
        .center()
        .focused(true);

    #[cfg(windows)]
    let builder = builder
        .initialization_script(
            "try{document.documentElement.classList.add('vibrant')}catch(_){}window.addEventListener('DOMContentLoaded',()=>document.documentElement.classList.add('vibrant'));",
        )
        // Zeph's own profile, not the main account's: the password is typed here
        // and that account may run browser extensions.
        .data_directory(management)
        .transparent(true)
        .effects(
            tauri::window::EffectsBuilder::new()
                .effect(tauri::window::Effect::Acrylic)
                .build(),
        );

    #[cfg(not(windows))]
    let builder = builder.background_color(tauri::utils::config::Color(11, 18, 32, 255));

    let built = builder.build();

    if let Ok(win) = built {
        crate::appicon::set_taskbar_icon(&win.as_ref().window(), &crate::appicon::current(app));
        // Unlock can race a queued window creation; never leave a stale lock
        // screen on top after authentication has already succeeded.
        if is_unlocked(app)
            || !app
                .state::<LockState>()
                .prompt_requested
                .load(Ordering::SeqCst)
        {
            let _ = win.destroy();
            return;
        }
        #[cfg(windows)]
        apply_windows_lock_chrome(&win.as_ref().window());
        let app_handle = app.clone();
        win.on_window_event(move |event| match event {
            tauri::WindowEvent::CloseRequested { api, .. } => {
                if !is_unlocked(&app_handle) {
                    api.prevent_close();
                }
            }
            tauri::WindowEvent::Focused(focused) => {
                if let Some(state) = app_handle.try_state::<LockState>() {
                    state.lock_focused.store(*focused, Ordering::SeqCst);
                }
            }
            _ => {}
        });
        focus_lock_on_main(app);
    }
}

/// Apply native Windows 11 rounded corners and dark/light backdrop hint to the
/// frameless lock window; safely ignored on older Windows builds.
#[cfg(windows)]
fn apply_windows_lock_chrome(win: &tauri::Window) {
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND, DWM_WINDOW_CORNER_PREFERENCE,
    };
    let Ok(hwnd) = win.hwnd() else { return };
    let corner: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    let is_dark = match crate::theme::current().as_str() {
        crate::theme::DARK => true,
        crate::theme::LIGHT => false,
        _ => matches!(win.theme(), Ok(tauri::Theme::Dark)),
    };
    let dark_mode: i32 = i32::from(is_dark);
    unsafe {
        // SAFETY: `hwnd` is a live top-level Win32 window handle and both
        // attributes expect a pointer to their fixed-size stack representation.
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark_mode as *const i32).cast(),
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// Dismiss the active lock screen back to the tray without unlocking.
/// Clears `prompt_requested` so any queued creation or unlock race stays consistent.
pub fn hide_lock_prompt(app: &AppHandle) {
    let state = app.state::<LockState>();
    state.prompt_requested.store(false, Ordering::SeqCst);
    state.lock_focused.store(false, Ordering::SeqCst);
    if let Some(w) = app.get_webview_window("lock") {
        let _ = w.hide();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_in_use_is_restored_last_and_gets_the_focus() {
        let windows = || {
            vec![
                "detached-acct-1".to_string(),
                "main".into(),
                "settings".into(),
            ]
        };
        let mut hidden = windows();
        front_last(&mut hidden, Some("detached-acct-1"));
        assert_eq!(hidden, ["main", "settings", "detached-acct-1"]);
        // Nothing in use, or a window that was not visible: the order stays.
        for front in [None, Some("gone")] {
            let mut hidden = windows();
            front_last(&mut hidden, front);
            assert_eq!(hidden, windows());
        }
    }

    #[test]
    fn should_hide_covers_accounts_and_settings() {
        assert!(should_hide("wa-default"));
        assert!(should_hide("wa-acct-3"));
        assert!(should_hide("settings"));
        assert!(should_hide("preview"));
        assert!(should_hide(crate::extensions::OPTIONS_LABEL));
        assert!(should_hide("callpopup-wa-default-1"));
    }

    #[test]
    fn should_hide_never_hides_the_lock_window() {
        assert!(!should_hide("lock"));
        assert!(!should_hide("some-future-internal-panel"));
    }

    #[test]
    fn throttle_delay_grows_then_caps() {
        assert_eq!(throttle_delay(0), Duration::ZERO);
        assert_eq!(throttle_delay(2), Duration::ZERO);
        assert_eq!(throttle_delay(3), Duration::from_secs(2));
        assert_eq!(throttle_delay(4), Duration::from_secs(4));
        assert_eq!(throttle_delay(50), Duration::from_secs(60));
    }

    #[test]
    fn throttle_blocks_after_repeated_failures_and_resets() {
        let t0 = Instant::now();
        let mut t = UnlockThrottle::default();
        for _ in 0..2 {
            t.record_failure(t0);
            assert!(t.check(t0).is_ok());
        }
        t.record_failure(t0);
        assert!(t.check(t0).is_err());
        assert!(t.check(t0 + Duration::from_secs(5)).is_ok());
        t.record_success();
        assert!(t.check(t0).is_ok());
    }

    #[test]
    fn password_validation() {
        assert!(validate_new_password("abcdef", "abcdef").is_ok());
        assert!(validate_new_password("abcdef", "abcdeg").is_err());
        assert!(validate_new_password("abc", "abc").is_err());
    }

    #[test]
    fn is_lock_label_matches_only_lock() {
        assert!(is_lock_label("lock"));
        assert!(!is_lock_label("settings"));
        assert!(!is_lock_label("wa-default"));
    }

    #[test]
    fn lock_transitions_hide_to_tray_without_prompting() {
        assert!(!should_prompt_on_lock(LockTrigger::Manual));
        assert!(!should_prompt_on_lock(LockTrigger::Hide));
        assert!(!should_prompt_on_lock(LockTrigger::Idle));
    }

    #[test]
    fn focus_lock_prompt_only_when_locked_and_prompted() {
        assert!(should_focus_lock_prompt(false, true));
        assert!(!should_focus_lock_prompt(false, false));
        assert!(!should_focus_lock_prompt(true, true));
        assert!(!should_focus_lock_prompt(true, false));
    }

    #[test]
    fn webview_focus_requested_only_when_locked_prompted_and_unfocused() {
        assert!(should_request_webview_focus(false, true, false));
        assert!(!should_request_webview_focus(false, true, true));
        assert!(!should_request_webview_focus(false, false, false));
        assert!(!should_request_webview_focus(false, false, true));
        assert!(!should_request_webview_focus(true, true, false));
        assert!(!should_request_webview_focus(true, true, true));
        assert!(!should_request_webview_focus(true, false, false));
        assert!(!should_request_webview_focus(true, false, true));
    }
}
