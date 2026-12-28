//! Narrow page adapter API. Never grant account/password management to WhatsApp.
use crate::i18n::tr;
use crate::{accounts, notify};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Webview};
/// Process start, for the "chat list ready" startup timing in the log.
pub static STARTED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
static FIRST_CHAT_LIST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[derive(Default)]
pub struct Integration(pub Mutex<HashMap<String, Adapter>>);
#[derive(Clone, Default, Serialize)]
pub struct Adapter {
    pub mounted: bool,
    pub detector: bool,
    /// The chat list (`#pane-side`) is on screen: WhatsApp finished loading.
    pub loaded: bool,
    pub theme: Option<String>,
    #[serde(skip)]
    pub last_signal: Option<Instant>,
    #[serde(skip)]
    pub signals: u32,
}
pub fn local_url(u: &tauri::Url) -> bool {
    matches!(
        (u.scheme(), u.host_str()),
        ("tauri", Some("localhost")) | ("http" | "https", Some("tauri.localhost"))
    )
}
pub fn trusted_local(v: &Webview) -> bool {
    (matches!(v.label(), "settings" | "lock" | crate::mode_menu::LABEL)
        || v.label().starts_with("shell-"))
        && v.url().is_ok_and(|u| local_url(&u))
}
pub fn local(v: &Webview, app: &AppHandle) -> Result<(), String> {
    if !trusted_local(v) || !v.url().is_ok_and(|u| local_url(&u)) {
        return Err("forbidden".into());
    }
    crate::lock::require_unlocked(app)
}
pub fn remote(v: &Webview) -> Result<(), String> {
    if !v.label().starts_with("wa-")
        || !v
            .url()
            .is_ok_and(|u| u.scheme() == "https" && u.host_str() == Some("web.whatsapp.com"))
    {
        return Err("forbidden".into());
    }
    Ok(())
}
#[derive(Clone, Serialize)]
pub struct DisplayAccount {
    pub id: String,
    pub name: String,
    pub unread: u32,
    pub detached: bool,
    pub is_default: bool,
}
pub fn display_accounts(app: &AppHandle) -> Vec<DisplayAccount> {
    let f = accounts::load(app);
    let counts = crate::lock::guard(&app.state::<accounts::UnreadMap>()).clone();
    let startup = accounts::startup_account(&f).map(|a| a.id.clone());
    let mut list = f.accounts.clone();
    list.sort_by_key(|a| a.order);
    list.into_iter()
        .map(|a| DisplayAccount {
            id: a.id.clone(),
            name: a.name,
            unread: crate::unread::visible(counts.get(&a.id).copied().unwrap_or(0)),
            detached: cfg!(windows)
                && app
                    .get_webview(&accounts::window_label(&a.id))
                    .is_some_and(|v| v.window().label().starts_with("detached-")),
            is_default: startup.as_deref() == Some(&a.id),
        })
        .collect()
}
#[derive(Serialize)]
pub struct BridgeState {
    pub accounts: Vec<DisplayAccount>,
    pub current_id: String,
    pub native_notifications: bool,
    pub notification_epoch: u64,
    pub notifications_locked: bool,
    pub notify_when_locked: bool,
    pub windows: bool,
    pub accent: String,
    pub motion: String,
}
fn bridge_state_with(
    app: &AppHandle,
    label: &str,
    settings: &crate::settings::Settings,
    accounts: &[DisplayAccount],
    unlocked: bool,
) -> BridgeState {
    BridgeState {
        accounts: if unlocked {
            accounts.to_vec()
        } else {
            vec![]
        },
        current_id: accounts::id_from_label(label).unwrap_or("").into(),
        // Route page Notification() through commands::notify -> windows_toast
        // (with click dispatch) so WebView2's built-in popup cannot leak;
        // NotificationReceived stays active for workers and native_ready reports it.
        native_notifications: false,
        notification_epoch: app.state::<notify::Recent>().epoch(),
        notifications_locked: !unlocked,
        notify_when_locked: settings.notify_when_locked,
        windows: cfg!(windows),
        motion: crate::look::motion(settings).into(),
        accent: settings.accent.clone(),
    }
}
fn bridge_state(app: &AppHandle, label: &str) -> BridgeState {
    let settings = crate::settings::load(app);
    let unlocked = crate::lock::is_unlocked(app);
    let accounts = if unlocked {
        display_accounts(app)
    } else {
        vec![]
    };
    bridge_state_with(app, label, &settings, &accounts, unlocked)
}
#[tauri::command]
pub fn integration_state(window: Webview, app: AppHandle) -> Result<BridgeState, String> {
    remote(&window)?;
    Ok(bridge_state(&app, window.label()))
}
pub fn broadcast(app: &AppHandle) {
    let settings = crate::settings::load(app);
    let unlocked = crate::lock::is_unlocked(app);
    let accounts = if unlocked {
        display_accounts(app)
    } else {
        vec![]
    };
    for (label, v) in app.webviews() {
        if label.starts_with("wa-") {
            let state = bridge_state_with(app, &label, &settings, &accounts, unlocked);
            if let Ok(json) = serde_json::to_string(&state) {
                let _ = v.eval(format!("window.__zephState && window.__zephState({json})"));
            }
        } else if label == "settings" {
            let _ = v.eval("typeof loadAccounts === 'function' && !accountsBusy && loadAccounts()");
        } else if label.starts_with("shell-") {
            let current = crate::sessions::selected(app, v.window().label())
                .and_then(|label| accounts::id_from_label(&label).map(str::to_owned));
            if let Ok(json) = serde_json::to_string(&current) {
                let _ = v.eval(format!("window.refresh && window.refresh({json})"));
            }
        }
    }
}
#[tauri::command(async)]
pub fn report_integration(
    window: Webview,
    app: AppHandle,
    mounted: bool,
    detector: bool,
    loaded: Option<bool>,
    theme: Option<String>,
) -> Result<(), String> {
    let loaded = loaded.unwrap_or(false);
    remote(&window)?;
    {
        let state = app.state::<Integration>();
        let mut m = crate::lock::guard(&state.0);
        let a = m.entry(window.label().into()).or_default();
        update_adapter(a, mounted, detector, loaded, theme);
    }
    // Fallback chrome only when the chat list loaded but our controls could not
    // attach; while WhatsApp is still loading the window keeps a single title bar.
    crate::sessions::integration_changed(&app, window.label(), mounted || !loaded);
    crate::dlog::log(&format!(
        "integration: layout completed controls_mounted={mounted} detector={detector}"
    ));
    if loaded && !FIRST_CHAT_LIST.swap(true, std::sync::atomic::Ordering::SeqCst) {
        if let Some(t) = STARTED.get() {
            crate::dlog::log(&format!(
                "startup: first chat list ready after {:.1}s",
                t.elapsed().as_secs_f64()
            ));
        }
    }
    if loaded {
        // The first chat list is on screen: start the staggered accounts.
        let ui = app.clone();
        let _ = app.run_on_main_thread(move || crate::window::open_deferred_accounts(&ui));
    }
    Ok(())
}
#[derive(Deserialize)]
pub struct MessageSignal {
    pub id: String,
    pub active: bool,
    pub muted: Option<bool>,
}
#[tauri::command]
pub fn report_message_signal(
    window: Webview,
    app: AppHandle,
    signal: MessageSignal,
) -> Result<(), String> {
    remote(&window)?;
    if !cfg!(windows) {
        return Ok(());
    }
    if signal.id.is_empty() || signal.id.len() > 180 {
        return Err("invalid signal".into());
    }
    let state = app.state::<Integration>();
    let mut m = crate::lock::guard(&state.0);
    let a = m.entry(window.label().into()).or_default();
    // Bound abusive/faulty adapters independently of the JavaScript limiter.
    if a.last_signal
        .is_none_or(|t| t.elapsed() > Duration::from_secs(60))
    {
        a.last_signal = Some(Instant::now());
        a.signals = 0;
    }
    if a.signals >= 600 {
        return Ok(());
    }
    a.signals += 1;
    drop(m);
    notify::visual_signal(
        &app,
        window.label(),
        &signal.id,
        signal.active,
        signal.muted,
    );
    Ok(())
}
#[derive(Serialize)]
pub struct ShellState {
    pub mode: String,
    /// Normal, focus, work or personal: see `accounts::Mode`.
    pub app_mode: accounts::Mode,
    pub nav_style: String,
    pub active_id: Option<String>,
    pub lock_enabled: bool,
    /// Browser extensions are on: the bar shows their button.
    pub extensions: bool,
}
#[tauri::command]
pub fn shell_state(window: Webview, app: AppHandle) -> Result<ShellState, String> {
    local(&window, &app)?;
    let parent = window.window();
    let active_id = crate::sessions::selected(&app, parent.label())
        .and_then(|label| accounts::id_from_label(&label).map(str::to_owned));
    Ok(ShellState {
        mode: crate::sessions::shell_mode(&app, parent.label()).to_string(),
        nav_style: crate::sessions::nav_style().as_str().to_string(),
        active_id,
        lock_enabled: crate::applock::load(&app).is_active(),
        app_mode: accounts::load(&app).mode,
        extensions: crate::extensions::in_bar(&app),
    })
}
/// Switch the mode from the account bar or Settings.
#[tauri::command]
pub fn set_app_mode(window: Webview, app: AppHandle, mode: String) -> Result<(), String> {
    local(&window, &app)?;
    crate::lock::require_unlocked(&app)?;
    let mode = accounts::Mode::parse(&mode).ok_or("Modo inválido.")?;
    crate::window::apply_mode(&app, mode)
}
#[tauri::command]
pub fn toggle_privacy_blur(window: Webview, app: AppHandle) -> Result<(), String> {
    local(&window, &app)?;
    crate::window::toggle_privacy_blur(&app);
    Ok(())
}
#[tauri::command]
pub async fn open_app_panel(
    window: Webview,
    app: AppHandle,
    section: Option<String>,
) -> Result<(), String> {
    if window.label().starts_with("wa-") {
        remote(&window)?;
    } else {
        local(&window, &app)?;
    }
    if crate::sessions::enabled() {
        let parent = crate::mode_menu::opener(&app, &window);
        crate::mode_menu::close(&app, false);
        crate::sessions::open_panel(&app, Some(&parent)).map_err(|e| e.to_string())?;
        if section.as_deref() == Some("contas") {
            if let Some(v) = app.get_webview("settings") {
                let _ = v.eval(
                    "window.dispatchEvent(new HashChangeEvent('hashchange'));document.querySelector('a[href=\"#sec-contas\"]')?.click()",
                );
            }
        }
    } else {
        crate::window::open_settings_window(&app);
    }
    Ok(())
}
#[tauri::command]
pub fn close_app_panel(window: Webview, app: AppHandle) -> Result<(), String> {
    local(&window, &app)?;
    crate::sessions::close_panel(&app);
    Ok(())
}
#[tauri::command]
pub async fn detach_account(window: Webview, app: AppHandle, id: String) -> Result<(), String> {
    local(&window, &app)?;
    let _g = accounts::lock_mutations();
    #[cfg(windows)]
    {
        crate::sessions::detach(&app, &id)?;
        broadcast(&app);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(tr("Disponível no Windows").into())
    }
}
#[tauri::command]
pub async fn attach_account(window: Webview, app: AppHandle, id: String) -> Result<(), String> {
    local(&window, &app)?;
    let _g = accounts::lock_mutations();
    #[cfg(windows)]
    {
        crate::sessions::attach(&app, &id)?;
        broadcast(&app);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = id;
        Err(tr("Disponível no Windows").into())
    }
}
#[tauri::command]
pub fn reorder_accounts(window: Webview, app: AppHandle, ids: Vec<String>) -> Result<(), String> {
    local(&window, &app)?;
    let _g = accounts::lock_mutations();
    let mut f = accounts::load(&app);
    accounts::reorder(&mut f, &ids)?;
    accounts::save(&app, &f).map_err(|e| e.to_string())?;
    broadcast(&app);
    crate::tray::rebuild_menu(&app);
    Ok(())
}
#[derive(Serialize)]
pub struct Diagnostics {
    pub version: String,
    pub accounts: Vec<DisplayAccount>,
    pub adapters: HashMap<String, Adapter>,
    pub native: HashMap<String, bool>,
    pub recent: Vec<notify::Notice>,
    /// False while the activity log is paused.
    pub recording: bool,
}
/// Pause or resume the "Activity this session" log (issue #99). Local settings
/// window only; paused events are dropped, not queued.
#[tauri::command]
pub fn set_activity_recording(
    window: Webview,
    app: AppHandle,
    enabled: bool,
) -> Result<(), String> {
    local(&window, &app)?;
    app.state::<notify::Recent>().set_recording(enabled);
    Ok(())
}
/// Forget the entries already in the "Activity this session" log.
#[tauri::command]
pub fn clear_activity_log(window: Webview, app: AppHandle) -> Result<(), String> {
    local(&window, &app)?;
    app.state::<notify::Recent>().clear_records();
    Ok(())
}
#[tauri::command]
pub fn notification_diagnostics(window: Webview, app: AppHandle) -> Result<Diagnostics, String> {
    local(&window, &app)?;
    let accounts = display_accounts(&app);
    let native = accounts
        .iter()
        .map(|a| {
            (
                a.id.clone(),
                app.state::<notify::Recent>()
                    .native_ready(&accounts::window_label(&a.id)),
            )
        })
        .collect();
    Ok(Diagnostics {
        version: app.package_info().version.to_string(),
        accounts,
        adapters: crate::lock::guard(&app.state::<Integration>().0).clone(),
        native,
        recent: app.state::<notify::Recent>().records(),
        recording: app.state::<notify::Recent>().recording(),
    })
}
#[tauri::command]
pub fn test_notification(window: Webview, app: AppHandle) -> Result<String, String> {
    local(&window, &app)?;
    if !crate::settings::load(&app).notifications {
        return Err(tr("Ative as notificações antes do teste.").into());
    }
    let label = crate::lock::guard(&app.state::<accounts::ActiveAccount>()).clone();
    notify::from_account(
        &app,
        &label,
        tr("Teste do Zeph").as_ref(),
        tr("Se você está vendo este aviso, o Windows exibiu o teste.").as_ref(),
        None,
        notify::Source::Test,
    );
    Ok(tr("Teste solicitado. Confira o banner e a central do Windows; aceitação não confirma exibição.").into_owned())
}
#[tauri::command]
pub fn open_notification_settings(window: Webview, app: AppHandle) -> Result<(), String> {
    local(&window, &app)?;
    open_windows_settings("ms-settings:notifications")
}
/// The app that opens `whatsapp://` links; `None` where Settings has no row for it.
#[tauri::command]
pub fn whatsapp_link_app(
    window: Webview,
    app: AppHandle,
) -> Result<Option<crate::aumid::LinkApp>, String> {
    local(&window, &app)?;
    Ok(crate::aumid::link_app())
}
/// Only the user can change a default app, so this opens Windows' page for it.
#[tauri::command]
pub fn open_link_settings(window: Webview, app: AppHandle) -> Result<(), String> {
    local(&window, &app)?;
    // Another app removed since launch can take the registration with it.
    crate::aumid::register_links();
    open_windows_settings("ms-settings:defaultapps?registeredAppUser=Zeph")
}
#[cfg_attr(not(windows), allow(unused_variables))]
fn open_windows_settings(page: &str) -> Result<(), String> {
    #[cfg(windows)]
    {
        use windows::core::{w, HSTRING};
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let result = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                &HSTRING::from(page),
                None,
                None,
                SW_SHOWNORMAL,
            )
        };
        if result.0 as isize <= 32 {
            return Err(tr("Não foi possível abrir as configurações do Windows").into());
        }
    }
    Ok(())
}
fn update_adapter(a: &mut Adapter, mounted: bool, detector: bool, loaded: bool, theme: Option<String>) {
    a.mounted = mounted;
    a.detector = detector;
    a.loaded = loaded;
    a.theme = theme.filter(|t| matches!(t.as_str(), "dark" | "light"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updating_adapter_metadata_preserves_rate_limit() {
        let now = Instant::now();
        let mut a = Adapter {
            last_signal: Some(now),
            signals: 420,
            ..Default::default()
        };
        update_adapter(&mut a, true, true, true, Some("dark".into()));
        assert!(a.mounted && a.detector && a.loaded);
        assert_eq!(a.theme.as_deref(), Some("dark"));
        assert_eq!(a.signals, 420);
        assert_eq!(a.last_signal, Some(now));
    }
    #[test]
    fn local_origin_allowlist_is_exact() {
        for u in [
            "http://tauri.localhost/index.html",
            "tauri://localhost/index.html",
        ] {
            assert!(local_url(&u.parse().unwrap()));
        }
        for u in [
            "https://web.whatsapp.com",
            "http://localhost:8080",
            "https://tauri.localhost.evil.test",
        ] {
            assert!(!local_url(&u.parse().unwrap()));
        }
    }
}
