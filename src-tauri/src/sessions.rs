//! Single-window account ownership. One live WebView per profile; on Windows
//! detach moves it into its own window.
//!
//! Always on for Windows. On Linux and macOS it is the opt-in "Show all accounts
//! in one window" mode (see [`enabled`]); detach/attach and the native window
//! menu stay Windows-only.
#![cfg_attr(not(windows), allow(dead_code))]
use crate::accounts::{self, Account, ActiveAccount};
use crate::i18n::tr;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Mutex;
#[cfg(windows)]
use tauri::menu::{MenuBuilder, MenuItemBuilder, SubmenuBuilder};
use tauri::{AppHandle, Manager, WebviewBuilder, WebviewUrl, Window, WindowBuilder};

/// Whether this process hosts every account in one window. Fixed at startup:
/// changing the setting needs a restart, so no live window set is ever
/// converted between the two models.
static ENABLED: AtomicBool = AtomicBool::new(cfg!(windows));

/// Navigation chrome style in single-window mode (`Minimal`, `Top`, `Rail`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavStyle {
    Minimal = 0,
    Top = 1,
    Rail = 2,
}

impl NavStyle {
    pub fn parse(value: &str) -> Self {
        match value {
            crate::settings::NAV_STYLE_TOP => Self::Top,
            crate::settings::NAV_STYLE_RAIL => Self::Rail,
            _ => Self::Minimal,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => crate::settings::NAV_STYLE_MINIMAL,
            Self::Top => crate::settings::NAV_STYLE_TOP,
            Self::Rail => crate::settings::NAV_STYLE_RAIL,
        }
    }
}

/// Active navigation style for single-window chrome; updated live from Settings.
static NAV_STYLE: AtomicU8 = AtomicU8::new(NavStyle::Minimal as u8);

pub fn nav_style() -> NavStyle {
    match NAV_STYLE.load(Ordering::Relaxed) {
        1 => NavStyle::Top,
        2 => NavStyle::Rail,
        _ => NavStyle::Minimal,
    }
}

/// Start on the profile picker (the shell page's account cards) instead of
/// opening the startup account (issue #102). Consumed by the first
/// `open_account` call of the run.
static PICKER_PENDING: AtomicBool = AtomicBool::new(false);

pub fn request_startup_picker(on: bool) {
    PICKER_PENDING.store(on, Ordering::Relaxed);
}

/// Set once the startup picker is on screen. Until an account is chosen there,
/// the main slot is the picker's: accounts built later in the background
/// (`window::open_deferred_accounts`) must not take it.
static PICKER_SHOWN: AtomicBool = AtomicBool::new(false);

/// Does an account opened now become the main window's account? Only into an
/// empty slot, and never while the startup picker waits for a choice.
fn takes_main_slot(slot_empty: bool, picker_shown: bool) -> bool {
    slot_empty && !picker_shown
}

/// True when the window's chrome/menu must be shown for this account view.
/// When `Minimal` is off, `Top`/`Rail` or the detached native menu bar handles
/// switching and Settings; in `Minimal`, fallback kicks in only when in-page
/// controls stay unmounted (#129).
fn needs_top_bar(app: &AppHandle, label: &str) -> bool {
    nav_style() != NavStyle::Minimal || crate::lock::guard(&state(app).fallback).contains(label)
}

/// Mode sent to `shell.html` via `documentElement.dataset.mode`.
pub fn shell_mode(app: &AppHandle, parent: &str) -> &'static str {
    if parent != "main" {
        return "fallback";
    }
    if selected(app, parent).is_none() {
        return "picker";
    }
    match nav_style() {
        NavStyle::Top => "top",
        NavStyle::Rail => "rail",
        NavStyle::Minimal => "fallback",
    }
}

/// Windows always uses the single window. Elsewhere it is the value chosen by
/// [`init_mode`] at startup, `false` until then.
pub fn enabled() -> bool {
    cfg!(windows) || ENABLED.load(Ordering::Relaxed)
}

/// Decide the window model and initial nav style for this run from saved settings.
/// Menu-bar-only mode (macOS) wins over single-window; macOS older than 14
/// cannot isolate accounts, so it keeps the one-account-per-window path.
pub fn init_mode(s: &crate::settings::Settings) {
    let style = crate::settings::sanitize_nav_style(&s.nav_style, s.page_overlays);
    NAV_STYLE.store(NavStyle::parse(&style) as u8, Ordering::Relaxed);
    if cfg!(windows) {
        return;
    }
    let menubar = cfg!(target_os = "macos") && s.menubar_only && crate::menubar::supported();
    let isolated = crate::window::ensure_isolation_supported().is_ok();
    ENABLED.store(s.single_window && !menubar && isolated, Ordering::Relaxed);
}

#[derive(Default)]
pub struct Sessions {
    main_active: Mutex<Option<String>>,
    fallback: Mutex<HashSet<String>>,
    pending: Mutex<Option<String>>,
    panel_parent: Mutex<Option<String>>,
    panel_closed_at: Mutex<Option<std::time::Instant>>,
    menus_hidden: Mutex<HashMap<String, bool>>,
    view_visibility: Mutex<HashMap<String, bool>>,
    applied_bounds: Mutex<HashMap<String, (i32, i32, u32, u32)>>,
    pending_layout: Mutex<HashSet<String>>,
    /// Latest controls report per account view, applied once it has held
    /// for FALLBACK_SETTLE (see `integration_changed`).
    controls_seq: Mutex<HashMap<String, u64>>,
    /// When each account view was last shown (or built), for idle sleep.
    last_seen: Mutex<HashMap<String, std::time::Instant>>,
}

fn state(app: &AppHandle) -> tauri::State<'_, Sessions> {
    app.state::<Sessions>()
}

fn set_view_visible(app: &AppHandle, view: &tauri::Webview, visible: bool) {
    let changed = {
        let s = state(app);
        let mut map = crate::lock::guard(&s.view_visibility);
        map.insert(view.label().into(), visible) != Some(visible)
    };
    // Release the cache lock before COM: showing can generate native events.
    if changed {
        if visible {
            state(app)
                .applied_bounds
                .lock()
                .unwrap()
                .remove(view.label());
        }
        #[cfg(target_os = "linux")]
        let result = set_gtk_visible(view, visible);
        #[cfg(not(target_os = "linux"))]
        let result = if visible { view.show() } else { view.hide() };
        if result.is_err() {
            state(app)
                .view_visibility
                .lock()
                .unwrap()
                .remove(view.label());
        }
    }
}

/// Native focus/resize callbacks execute while Tauri owns listener locks.
/// Only queue here; COM geometry/visibility must run after that callback exits.
pub fn schedule_layout(app: &AppHandle, parent: &str) {
    if !state(app)
        .pending_layout
        .lock()
        .unwrap()
        .insert(parent.into())
    {
        return;
    }
    let handle = app.clone();
    let parent = parent.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        let ui = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            crate::lock::guard(&state(&ui).pending_layout).remove(&parent);
            layout(&ui, &parent);
        });
    });
}
fn forget_view_geometry(app: &AppHandle, label: &str) {
    crate::lock::guard(&state(app).applied_bounds).remove(label);
    crate::lock::guard(&state(app).view_visibility).remove(label);
}

fn reparent_on_ui(app: &AppHandle, view: &tauri::Webview, parent: &Window) -> Result<(), String> {
    let handle = app.clone();
    let view = view.clone();
    let parent = parent.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let _health = crate::ui_health::enter("reparent webview");
        // Wry holds its window-id mutex until reparent returns. Doing that on
        // a worker deadlocks if the UI is concurrently processing layout for
        // that same dispatcher. Hide first so focus callbacks have completed.
        set_view_visible(&handle, &view, false);
        forget_view_geometry(&handle, view.label());
        let result = view.reparent(&parent).map_err(|e| e.to_string());
        let _ = tx.send(result);
    })
    .map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

pub fn initialize(app: &AppHandle, hidden: bool) -> tauri::Result<Window> {
    if let Some(w) = app.get_window("main") {
        return Ok(w);
    }
    let icon = crate::appicon::current(app);
    let w = WindowBuilder::new(app, "main")
        .title("Zeph")
        .background_color(tauri::utils::config::Color(11, 18, 32, 255))
        .inner_size(1100., 800.)
        .min_inner_size(560., 480.)
        .decorations(crate::decorations::show(app))
        .icon(icon.big.clone())?
        .visible(!hidden)
        .build()?;
    crate::appicon::set_taskbar_icon(&w, &icon);
    #[cfg(windows)]
    install_menu(app, &w)?;
    let shell = WebviewBuilder::new("shell-main", WebviewUrl::App("shell.html".into()))
        .initialization_script(crate::i18n::init_script())
        .initialization_script(crate::look::init_script(app))
        .data_directory(app.path().app_data_dir()?.join("management"))
        .on_navigation(crate::integration::local_url);
    let shell_view = w.add_child(
        shell,
        tauri::LogicalPosition::new(0., 0.),
        tauri::LogicalSize::new(1100., 800.),
    )?;
    prepare_view(&shell_view);
    set_view_visible(app, &shell_view, false);
    #[cfg(target_os = "linux")]
    pin_shell_height(&shell_view);
    #[cfg(not(target_os = "linux"))]
    let _ = shell_view;
    let a = app.clone();
    w.on_window_event(move |event| match event {
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
            schedule_layout(&a, "main")
        }
        tauri::WindowEvent::Focused(focused) => {
            if *focused {
                crate::look::on_focus(&a);
                let label = crate::lock::guard(&state(&a).main_active).clone();
                if let Some(label) = label {
                    *a.state::<ActiveAccount>().lock().unwrap() = label;
                }
            }
            schedule_layout(&a, "main");
        }
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let handle = a.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let ui = handle.clone();
                let _ = handle.run_on_main_thread(move || {
                    if crate::settings::load(&ui).close_to_tray {
                        if crate::applock::load(&ui)
                            .locks_on_hide_in(crate::accounts::load(&ui).mode)
                        {
                            crate::lock::lock_on_hide(&ui);
                        }
                        if let Some(w) = ui.get_window("main") {
                            let _ = w.hide();
                            layout(&ui, "main");
                        }
                    } else {
                        ui.exit(0);
                    }
                });
            });
        }
        _ => {}
    });
    // #91: the shell child is created at a fixed 1100x800 and only resized by the
    // handlers above. A maximized/fullscreen size restored by the window-state
    // plugin lands before they exist, leaving the shell (empty-state card and top
    // bar) stuck at its initial size in the top-left. Apply the real size now.
    schedule_layout(app, "main");
    Ok(w)
}

/// wry's `set_visible(true)` calls `show_all`, a no-op on the `no_show_all`
/// views from [`prepare_view`], so flip the GTK widget directly.
#[cfg(target_os = "linux")]
fn set_gtk_visible(view: &tauri::Webview, visible: bool) -> tauri::Result<()> {
    view.with_webview(move |platform| {
        use gtk::prelude::{StaticType, WidgetExt};
        let wv = platform.inner();
        // The recovery bar lives in a pinned scrolled-window wrapper.
        let wrap = wv.ancestor(gtk::ScrolledWindow::static_type());
        if visible {
            if let Some(w) = &wrap {
                w.show();
            }
            wv.show();
        } else {
            wv.hide();
            if let Some(w) = &wrap {
                w.hide();
            }
        }
    })
}

/// GTK: `Window::show` runs `show_all`, which would re-show every child view
/// we deliberately hid (all accounts stacked in the box). Exempt the view so
/// only our explicit `show()`/`hide()` calls change its visibility.
pub(crate) fn prepare_view(view: &tauri::Webview) {
    #[cfg(target_os = "linux")]
    {
        let _ = view.with_webview(|platform| {
            use gtk::prelude::WidgetExt;
            platform.inner().set_no_show_all(true);
        });
    }
    #[cfg(not(target_os = "linux"))]
    let _ = view;
}

/// GTK packs child webviews into a vertical box, so bounds do not apply, and a
/// WebKit view reports a large natural height that a plain size request cannot
/// shrink. Wrap the recovery bar in a non-propagating scrolled window pinned to
/// its slim height, packed first (top) and not expanding.
#[cfg(target_os = "linux")]
fn pin_shell_height(view: &tauri::Webview) {
    let _ = view.with_webview(|platform| {
        use gtk::prelude::{BoxExt, Cast, ContainerExt, ScrolledWindowExt, WidgetExt};
        let wv = platform.inner();
        let Some(parent) = wv.parent().and_then(|p| p.downcast::<gtk::Box>().ok()) else {
            return;
        };
        let wrap = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        wrap.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
        wrap.set_min_content_height(48);
        wrap.set_propagate_natural_height(false);
        wrap.set_vexpand(false);
        wrap.set_no_show_all(true);
        parent.remove(&wv);
        wrap.add(&wv);
        parent.pack_start(&wrap, false, false, 0);
        parent.reorder_child(&wrap, 0);
        wv.set_vexpand(false);
    });
}

/// Rebuild the native window menu after a language change.
#[cfg(windows)]
pub fn refresh_menus(app: &AppHandle) {
    for (label, w) in app.windows() {
        if label == "main" || label.starts_with("detached-") {
            let _ = install_menu(app, &w);
        }
    }
}

#[cfg(windows)]
fn install_menu(app: &AppHandle, w: &Window) -> tauri::Result<()> {
    let accounts = MenuItemBuilder::with_id("app.accounts", tr("Contas"))
        .accelerator("Ctrl+Shift+A")
        .build(app)?;
    let settings = MenuItemBuilder::with_id("app.settings", tr("Configurações do Zeph"))
        .accelerator("Ctrl+,")
        .build(app)?;
    let back = MenuItemBuilder::with_id("app.back", tr("Voltar ao WhatsApp")).build(app)?;
    // Issue #80: a visible way to the privacy blur panel besides Ctrl+Shift+P.
    let privacy =
        MenuItemBuilder::with_id("app.privacy", tr("Desfoque de privacidade…")).build(app)?;
    let reload = MenuItemBuilder::with_id("app.reload", tr("Recarregar conta")).build(app)?;
    let lock = MenuItemBuilder::with_id("app.lock", tr("Bloquear")).build(app)?;
    let quit = MenuItemBuilder::with_id("app.quit", tr("Sair do Zeph")).build(app)?;
    let submenu = SubmenuBuilder::new(app, "Zeph")
        .items(&[&accounts, &settings, &back, &privacy, &reload, &lock, &quit])
        .build()?;
    let menu = MenuBuilder::new(app).item(&submenu).build()?;
    w.set_menu(menu)?;
    // set_menu shows the bar; re-apply the current visibility right away.
    crate::lock::guard(&state(app).menus_hidden).remove(w.label());
    sync_menu(app, w.label());
    let a = app.clone();
    let parent = w.label().to_string();
    w.on_menu_event(move |_, event| {
        let a=a.clone(); let parent=parent.clone(); let id=event.id().as_ref().to_string();
        tauri::async_runtime::spawn_blocking(move || {
            match id.as_str() {
                "app.accounts" | "app.settings" => {
                    let _=open_panel(&a,Some(&parent));
                    if id=="app.accounts" { if let Some(v)=a.get_webview("settings") { let _=v.eval("window.dispatchEvent(new HashChangeEvent('hashchange'));document.querySelector('a[href=\"#sec-contas\"]').click()"); } }
                },
                "app.back"=>close_panel(&a),
                "app.privacy"=> {
                    if crate::lock::is_unlocked(&a) {
                        close_panel(&a);
                        if let Some(label)=selected(&a,&parent) {
                            if let Some(v)=a.get_webview(&label) { let _=v.eval(crate::window::PRIVACY_PANEL_JS); }
                        }
                    }
                },
                "app.reload"=> { if crate::lock::is_unlocked(&a) { if let Some(label)=selected(&a,&parent) { if let Some(v)=a.get_webview(&label) { let _=v.reload(); } } } },
                "app.lock"=> { if crate::applock::load(&a).is_active() { crate::lock::lock_now(&a); } },
                "app.quit"=>a.exit(0),
                _=>{}
            }
        });
    });
    Ok(())
}

/// `data-theme` for Zeph's own pages shown over `account`: the Theme
/// setting when forced, else what WhatsApp's page reported for that account.
fn page_theme(app: &AppHandle, account: Option<&str>) -> String {
    let detected = account.and_then(|label| {
        app.state::<crate::integration::Integration>()
            .0
            .lock()
            .unwrap()
            .get(label)
            .and_then(|a| a.theme.clone())
    });
    crate::theme::resolve(&crate::theme::current(), detected)
}

/// Light or dark, as the account bar of this window shows it.
#[cfg(windows)]
pub fn bar_theme(app: &AppHandle, parent: &str) -> String {
    page_theme(app, selected(app, parent).as_deref())
}

/// Re-apply `data-theme` to the open panel and shells after the Theme setting
/// changed.
pub fn refresh_theme(app: &AppHandle) {
    if let Some(panel) = app.get_webview("settings") {
        let window = panel.window();
        let theme = page_theme(app, selected(app, window.label()).as_deref());
        if let Ok(json) = serde_json::to_string(&theme) {
            let _ = panel.eval(format!("document.documentElement.dataset.theme={json}"));
        }
    }
    if let Some(lock) = app.get_webview_window("lock") {
        let theme = crate::theme::current();
        if let Ok(json) = serde_json::to_string(&theme) {
            let _ = lock.eval(format!("document.documentElement.dataset.theme={json}"));
        }
    }
    if let Some(preview) = app.get_webview_window("preview") {
        let theme = page_theme(app, None);
        if let Ok(json) = serde_json::to_string(&theme) {
            let _ = preview.eval(format!("document.documentElement.dataset.theme={json}"));
        }
    }
    let parents: std::collections::BTreeSet<String> = app
        .webviews()
        .into_values()
        .filter(|v| v.label().starts_with("shell-"))
        .map(|v| v.window().label().to_string())
        .collect();
    for parent in parents {
        layout(app, &parent);
    }
}

pub(crate) fn panel_parent(app: &AppHandle) -> Option<String> {
    crate::lock::guard(&state(app).panel_parent).clone()
}

pub fn selected(app: &AppHandle, parent: &str) -> Option<String> {
    if parent == "main" {
        return crate::lock::guard(&state(app).main_active).clone();
    }
    app.webviews()
        .into_iter()
        .find(|(l, v)| l.starts_with("wa-") && v.window().label() == parent)
        .map(|(l, _)| l)
}

/// The account in front of the person: the main window's, else one in a window
/// of its own. None while nothing is visible or the profile picker is open.
pub fn on_screen(app: &AppHandle) -> Option<tauri::Webview> {
    let windows = app.windows();
    let mut labels: Vec<&String> = windows
        .iter()
        .filter(|(_, w)| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true))
        .map(|(label, _)| label)
        .collect();
    labels.sort_by_key(|label| (label.as_str() != "main", label.as_str()));
    labels
        .into_iter()
        .find_map(|label| app.get_webview(&selected(app, label)?))
}

pub fn open_account(app: &AppHandle, account: &Account, hidden: bool) -> tauri::Result<()> {
    let parent = initialize(app, hidden)?;
    let label = accounts::window_label(&account.id);
    // The first account of a run stays built (it keeps connecting in the
    // background) but is not selected, so the picker shows.
    let picker = PICKER_PENDING.swap(false, Ordering::Relaxed);
    if app.get_webview(&label).is_none() {
        let view = crate::window::build_account_view(app, &parent, account)?;
        set_view_visible(app, &view, false);
        crate::lock::guard(&state(app).last_seen).insert(label.clone(), std::time::Instant::now());
    }
    if picker {
        PICKER_SHOWN.store(true, Ordering::Relaxed);
        layout(app, "main");
        return Ok(());
    }
    let slot_empty = crate::lock::guard(&state(app).main_active).is_none();
    if takes_main_slot(slot_empty, PICKER_SHOWN.load(Ordering::Relaxed)) {
        *crate::lock::guard(&state(app).main_active) = Some(label.clone());
    }
    if !hidden {
        activate(app, &label);
    } else {
        layout(app, "main");
    }
    Ok(())
}

pub fn activate(app: &AppHandle, label: &str) {
    // Commit identity, visibility, title and published state in one UI task.
    // Calls from notifications, tray and IPC must never interleave these steps.
    let handle = app.clone();
    let label = label.to_string();
    if app
        .run_on_main_thread(move || activate_on_main(&handle, &label))
        .is_err()
    {
        crate::dlog::log("account activation: UI dispatch failed");
    }
}

fn activate_on_main(app: &AppHandle, label: &str) {
    let _health = crate::ui_health::enter("account activation");
    if !crate::lock::is_unlocked(app) {
        *crate::lock::guard(&state(app).pending) = Some(label.to_string());
        crate::lock::show_lock_window(app);
        return;
    }
    if app.get_webview(label).is_none() {
        // Switched to an account the staggered startup has not built yet.
        let account = accounts::id_from_label(label).and_then(|id| {
            accounts::load(app)
                .accounts
                .into_iter()
                .find(|a| a.id == id)
        });
        if let Some(account) = account {
            let _ = crate::window::open_account_window(app, &account, true);
        }
    }
    let Some(view) = app.get_webview(label) else {
        return;
    };
    let parent = view.window();
    {
        let now = std::time::Instant::now();
        // The account being switched away from was on screen until now.
        let previous = crate::lock::guard(&state(app).main_active).clone();
        let sessions = state(app);
        let mut seen = crate::lock::guard(&sessions.last_seen);
        if let Some(previous) = previous {
            seen.insert(previous, now);
        }
        seen.insert(label.to_string(), now);
    }
    if parent.label() == "main" {
        *crate::lock::guard(&state(app).main_active) = Some(label.to_string());
    }
    if let Some(panel) = app.get_webview("settings") {
        if panel.window().label() == parent.label() {
            set_view_visible(app, &panel, false);
            *crate::lock::guard(&state(app).panel_parent) = None;
        }
    }
    for (other, v) in app.webviews() {
        if other.starts_with("wa-") && v.window().label() == parent.label() && other != label {
            set_view_visible(app, &v, false);
        }
    }
    *app.state::<ActiveAccount>().lock().unwrap() = label.to_string();
    sync_menu(app, parent.label());
    refresh_title(app, &parent, label);
    let _ = parent.show();
    let _ = parent.unminimize();
    set_view_visible(app, &view, true);
    // WebView2 must be visible before its final bounds/viewport are applied.
    layout(app, parent.label());
    let _ = parent.set_focus();
    let _ = view.set_focus();
    crate::integration::broadcast(app);
}

/// "Zeph — Personal · Work (3)": the shown account, then any other
/// account with unread chats, so they are visible without switching.
pub fn window_title(app: &AppHandle, label: &str) -> String {
    let f = accounts::load(app);
    let unread = app.state::<crate::accounts::UnreadMap>();
    let unread = crate::lock::guard(&unread);
    let shown = accounts::id_from_label(label);
    let name = f
        .accounts
        .iter()
        .find(|a| Some(a.id.as_str()) == shown)
        .map_or("WhatsApp", |a| a.name.as_str());
    let mut others: Vec<_> = f
        .accounts
        .iter()
        .filter(|a| Some(a.id.as_str()) != shown)
        .collect();
    others.sort_by_key(|a| a.order);
    let prefix = shown.map_or("", |id| accounts::window_title_prefix(&f, id));
    let mut title = format!("{prefix}Zeph — {name}");
    for a in others {
        if let Some(n) = unread
            .get(&a.id)
            .map(|n| crate::unread::visible(*n))
            .filter(|n| *n > 0)
        {
            title.push_str(&format!(" · {} ({n})", a.name));
        }
    }
    title
}

/// Title and (Windows) account colour of a window showing `label`.
pub fn refresh_title(app: &AppHandle, window: &Window, label: &str) {
    let _ = window.set_title(&window_title(app, label));
    #[cfg(windows)]
    crate::accent::apply(app, window, label);
}

/// Re-title every account window, after an unread count or a name changed.
pub fn refresh_titles(app: &AppHandle) {
    for (wlabel, w) in app.windows() {
        if wlabel == "main" || wlabel.starts_with("detached-") {
            if let Some(label) = selected(app, &wlabel) {
                refresh_title(app, &w, &label);
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ChromeLayout {
    shell_mode: &'static str,
    show_shell_chrome: bool,
    shell_rect: (i32, i32, u32, u32),
    account_rect: (i32, i32, u32, u32),
}

const TOP_BAR_HEIGHT: f64 = 44.0;
const FALLBACK_BAR_HEIGHT: f64 = 48.0;
const RAIL_WIDTH: f64 = 58.0;

fn chrome_layout(
    parent: &str,
    style: NavStyle,
    has_active: bool,
    fallback: bool,
    width: u32,
    height: u32,
    scale: f64,
) -> ChromeLayout {
    let w = width.max(1);
    let h = height.max(1);
    if parent != "main" {
        return ChromeLayout {
            shell_mode: "fallback",
            show_shell_chrome: false,
            shell_rect: (0, 0, w, 1),
            account_rect: (0, 0, w, h),
        };
    }
    if !has_active {
        return ChromeLayout {
            shell_mode: "picker",
            show_shell_chrome: true,
            shell_rect: (0, 0, w, h),
            account_rect: (0, 0, w, h),
        };
    }
    match style {
        NavStyle::Rail => {
            let rail = ((RAIL_WIDTH * scale).round() as u32).clamp(1, w.saturating_sub(1).max(1));
            ChromeLayout {
                shell_mode: "rail",
                show_shell_chrome: true,
                shell_rect: (0, 0, rail, h),
                account_rect: (rail as i32, 0, w.saturating_sub(rail).max(1), h),
            }
        }
        NavStyle::Top => {
            let bar =
                ((TOP_BAR_HEIGHT * scale).round() as u32).clamp(1, h.saturating_sub(1).max(1));
            ChromeLayout {
                shell_mode: "top",
                show_shell_chrome: true,
                shell_rect: (0, 0, w, bar),
                account_rect: (0, bar as i32, w, h.saturating_sub(bar).max(1)),
            }
        }
        NavStyle::Minimal if fallback => {
            let bar =
                ((FALLBACK_BAR_HEIGHT * scale).round() as u32).clamp(1, h.saturating_sub(1).max(1));
            ChromeLayout {
                shell_mode: "fallback",
                show_shell_chrome: true,
                shell_rect: (0, 0, w, bar),
                account_rect: (0, bar as i32, w, h.saturating_sub(bar).max(1)),
            }
        }
        NavStyle::Minimal => ChromeLayout {
            shell_mode: "fallback",
            show_shell_chrome: false,
            shell_rect: (0, 0, w, 1),
            account_rect: (0, 0, w, h),
        },
    }
}

fn should_show_shell(visible: bool, panel_open: bool, has_active: bool, top_offset: u32) -> bool {
    visible && !panel_open && (!has_active || top_offset > 0)
}

fn should_accept_fallback(
    controls_ok: bool,
    window_visible: bool,
    window_minimized: bool,
    unlocked: bool,
) -> bool {
    controls_ok || (window_visible && !window_minimized && unlocked)
}

pub fn layout(app: &AppHandle, parent: &str) {
    let handle = app.clone();
    let parent = parent.to_string();
    let _ = app.run_on_main_thread(move || layout_on_main(&handle, &parent));
}
fn layout_on_main(app: &AppHandle, parent: &str) {
    let _health = crate::ui_health::enter("account layout");
    let Some(w) = app.get_window(parent) else {
        return;
    };
    // A window that is its own page (file preview, call, extension options) has
    // nothing to arrange. Locking hides it like the others, and treating its page
    // as an inactive account here left it blank after unlocking.
    if app.get_webview(parent).is_some() {
        return;
    }
    // Child WebViews do not automatically inherit the native parent's hidden
    // or minimized state. Without this, document.hidden stays false and the
    // open chat may suppress its own desktop notification.
    let minimized = w.is_minimized().unwrap_or(false);
    let visible = w.is_visible().unwrap_or(false) && !minimized && crate::lock::is_unlocked(app);
    let active = selected(app, parent);
    let panel_open = crate::lock::guard(&state(app).panel_parent).as_deref() == Some(parent);
    // Keep the last usable viewport while minimized; don't turn it into 1x1.
    if minimized {
        for (_, view) in app.webviews() {
            if view.window().label() == parent {
                set_view_visible(app, &view, false);
            }
        }
        return;
    }
    let Ok(size) = w.inner_size() else { return };
    let scale = w.scale_factor().unwrap_or(1.0);
    let fallback_active = active
        .as_ref()
        .is_some_and(|l| crate::lock::guard(&state(app).fallback).contains(l));
    let chrome = chrome_layout(
        parent,
        nav_style(),
        active.is_some(),
        fallback_active,
        size.width,
        size.height,
        scale,
    );
    let shell_chrome_flag = u32::from(chrome.show_shell_chrome);
    let view_should_show = |label: &str| -> bool {
        if !visible {
            return false;
        }
        if label.starts_with("wa-") {
            !panel_open && active.as_deref() == Some(label)
        } else if label == "settings" {
            panel_open
        } else if label.starts_with("shell-") {
            should_show_shell(visible, panel_open, active.is_some(), shell_chrome_flag)
        } else {
            false
        }
    };
    let children: Vec<_> = app
        .webviews()
        .into_iter()
        .filter(|(_, v)| v.window().label() == parent)
        .collect();
    // Hide inactive views before resizing, then show active ones after bounds land
    // so a newly opened or resized child never flashes at stale geometry.
    for (label, v) in &children {
        if !view_should_show(label) {
            set_view_visible(app, v, false);
        }
    }
    for (label, v) in &children {
        // Use the current physical client size: no DPI rounding gap, and never
        // mutate the native menu from a resize callback (SetMenu emits WM_SIZE).
        let is_account = label.starts_with("wa-");
        let shell = label.starts_with("shell-");
        let geometry = if is_account {
            chrome.account_rect
        } else if shell {
            chrome.shell_rect
        } else {
            (0, 0, size.width.max(1), size.height.max(1))
        };
        let changed = state(app)
            .applied_bounds
            .lock()
            .unwrap()
            .insert(label.clone(), geometry)
            != Some(geometry);
        if changed {
            let _stage = crate::ui_health::enter("apply webview bounds");
            if v.set_bounds(tauri::Rect {
                position: tauri::PhysicalPosition::new(geometry.0, geometry.1).into(),
                size: tauri::PhysicalSize::new(geometry.2, geometry.3).into(),
            })
            .is_err()
            {
                crate::lock::guard(&state(app).applied_bounds).remove(label);
            }
        }
        if shell {
            let theme = page_theme(app, active.as_deref());
            if let (Ok(t_json), Ok(m_json)) = (
                serde_json::to_string(&theme),
                serde_json::to_string(&chrome.shell_mode),
            ) {
                let _ = v.eval(format!(
                    "if(document.documentElement){{if(document.documentElement.dataset.theme!=={t_json})document.documentElement.dataset.theme={t_json};if(document.documentElement.dataset.mode!=={m_json})document.documentElement.dataset.mode={m_json};}}"
                ));
            }
        }
    }
    for (label, v) in &children {
        if view_should_show(label) {
            set_view_visible(app, v, true);
        }
    }
}

// Tauri holds its menu mutex while SetMenu synchronously dispatches WM_SIZE.
// Changing menus inside layout re-enters that mutex and freezes the UI thread.
fn should_hide_native_menu(parent: &str, needs_bar: bool) -> bool {
    // `main` already provides the slim shell top bar (clickable logo + Settings),
    // so only detached windows need the native menu bar when fallback chrome is active.
    parent == "main" || !needs_bar
}

// Record transitions before invoking native APIs; resize only changes bounds.
fn sync_menu(app: &AppHandle, parent: &str) {
    // The native window menu exists on Windows only.
    if !cfg!(windows) {
        return;
    }
    let _health = crate::ui_health::enter("native menu");
    // Shown only on detached windows when the chat list loaded but the in-page
    // controls could not attach. On `main`, the slim shell top bar replaces it.
    let needs_bar = selected(app, parent).is_some_and(|label| needs_top_bar(app, &label));
    let hidden = should_hide_native_menu(parent, needs_bar);
    let changed = {
        let s = state(app);
        let mut menus = crate::lock::guard(&s.menus_hidden);
        menus.insert(parent.into(), hidden) != Some(hidden)
    };
    if changed {
        if let Some(w) = app.get_window(parent) {
            let result = if hidden { w.hide_menu() } else { w.show_menu() };
            if result.is_err() {
                crate::lock::guard(&state(app).menus_hidden).remove(parent);
            }
        }
    }
}

/// How long a controls report must hold before the fallback chrome follows it.
/// Showing or hiding the chrome moves the page, which re-lays WhatsApp's header
/// out and can flip the in-page controls; acting at once made the two chase
/// each other every frame. Brief flips never reach the layout.
const FALLBACK_SETTLE: std::time::Duration = std::time::Duration::from_secs(3);

pub fn integration_changed(app: &AppHandle, label: &str, controls_ok: bool) {
    // With a window per account there is no chrome to fall back to.
    if !enabled() {
        return;
    }
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    crate::lock::guard(&state(app).controls_seq).insert(label.to_string(), seq);
    let handle = app.clone();
    let label = label.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(FALLBACK_SETTLE);
        // A newer report for this view supersedes this one.
        if crate::lock::guard(&state(&handle).controls_seq).get(&label) != Some(&seq) {
            return;
        }
        let ui = handle.clone();
        let _ = handle.run_on_main_thread(move || apply_controls(&ui, &label, controls_ok));
    });
}

fn apply_controls(app: &AppHandle, label: &str, controls_ok: bool) {
    if !controls_ok {
        if nav_style() != NavStyle::Minimal {
            return;
        }
        // Ignore unmounted reports while the window is hidden, minimized, or
        // locked so unlocking never flashes the fallback bar over healthy views.
        let Some(v) = app.get_webview(label) else {
            return;
        };
        let parent = v.window();
        let win_visible = parent.is_visible().unwrap_or(false);
        let win_minimized = parent.is_minimized().unwrap_or(false);
        if !should_accept_fallback(
            false,
            win_visible,
            win_minimized,
            crate::lock::is_unlocked(app),
        ) {
            return;
        }
    }
    let s = state(app);
    let mut f = crate::lock::guard(&s.fallback);
    let changed = if controls_ok {
        f.remove(label)
    } else {
        f.insert(label.into())
    };
    drop(f);
    // Re-laying out for an unchanged state would only move the page again.
    if !changed {
        return;
    }
    if let Some(v) = app.get_webview(label) {
        let parent = v.window();
        if selected(app, parent.label()).as_deref() == Some(label) {
            sync_menu(app, parent.label());
            layout(app, parent.label());
        }
    }
}

/// Switch navigation style immediately without requiring an app restart.
pub fn apply_nav_style(app: &AppHandle, style: &str) {
    let next = NavStyle::parse(style);
    NAV_STYLE.store(next as u8, Ordering::Relaxed);
    {
        let s = state(app);
        crate::lock::guard(&s.fallback).clear();
        crate::lock::guard(&s.controls_seq).clear();
    }
    let no_overlay = next != NavStyle::Minimal;
    let script = format!(
        "window.__ZEPH_NO_OVERLAY={no_overlay};window.__zephRemount&&window.__zephRemount();"
    );
    for (label, v) in app.webviews() {
        if label.starts_with("wa-") {
            let _ = v.eval(&script);
        }
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        for (wlabel, _) in handle.windows() {
            if wlabel == "main" || wlabel.starts_with("detached-") {
                sync_menu(&handle, &wlabel);
                layout_on_main(&handle, &wlabel);
            }
        }
        crate::integration::broadcast(&handle);
    });
}

pub fn detach(app: &AppHandle, id: &str) -> Result<(), String> {
    let _health = crate::ui_health::enter("detach account");
    crate::lock::require_unlocked(app)?;
    let label = accounts::window_label(id);
    let v = app
        .get_webview(&label)
        .ok_or_else(|| tr("Conta não está aberta").into_owned())?;
    if v.window().label() != "main" {
        activate(app, &label);
        return Ok(());
    }
    let parent_label = format!("detached-{id}");
    let icon = crate::appicon::for_account(app, id);
    let w = WindowBuilder::new(app, &parent_label)
        .title(tr("Zeph — Conta destacada"))
        .background_color(tauri::utils::config::Color(11, 18, 32, 255))
        .inner_size(1000., 760.)
        .min_inner_size(560., 480.)
        .decorations(crate::decorations::show(app))
        .icon(icon.big.clone())
        .map_err(|e| e.to_string())?
        .visible(false)
        .build()
        .map_err(|e| e.to_string())?;
    crate::appicon::set_taskbar_icon(&w, &icon);
    #[cfg(windows)]
    install_menu(app, &w).map_err(|e| e.to_string())?;
    reparent_on_ui(app, &v, &w)?;
    let a = app.clone();
    let account = id.to_string();
    let p = parent_label.clone();
    let l = label.clone();
    w.on_window_event(move |event| match event {
        tauri::WindowEvent::Resized(_) | tauri::WindowEvent::ScaleFactorChanged { .. } => {
            schedule_layout(&a, &p)
        }
        tauri::WindowEvent::Focused(true) => {
            crate::look::on_focus(&a);
            *a.state::<ActiveAccount>().lock().unwrap() = l.clone();
            schedule_layout(&a, &p);
        }
        tauri::WindowEvent::Focused(false) => schedule_layout(&a, &p),
        tauri::WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            let a = a.clone();
            let id = account.clone();
            tauri::async_runtime::spawn_blocking(move || {
                let _ = attach_after_window_close(&a, &id);
            });
        }
        _ => {}
    });
    choose_remaining(app, Some(&label));
    activate(app, &label);
    Ok(())
}

pub fn attach(app: &AppHandle, id: &str) -> Result<(), String> {
    attach_inner(app, id, true)
}

/// Closing a detached window returns its live WebView to the main window while
/// preserving the account that was already selected there. Explicitly choosing
/// “Reintegrar à janela” still activates the returned account via [`attach`].
fn attach_after_window_close(app: &AppHandle, id: &str) -> Result<(), String> {
    attach_inner(app, id, false)
}

fn attach_inner(app: &AppHandle, id: &str, activate_returned_account: bool) -> Result<(), String> {
    let _health = crate::ui_health::enter("attach account");
    crate::lock::require_unlocked(app)?;
    let label = accounts::window_label(id);
    let v = app
        .get_webview(&label)
        .ok_or_else(|| tr("Conta não está aberta").into_owned())?;
    let old = v.window();
    if old.label() == "main" {
        if activate_returned_account {
            activate(app, &label);
        }
        return Ok(());
    }
    let selected_before_close = crate::lock::guard(&state(app).main_active).clone();
    if let Some(panel) = app.get_webview("settings") {
        if panel.window().label() == old.label() {
            set_view_visible(app, &panel, false);
            *crate::lock::guard(&state(app).panel_parent) = None;
            reparent_on_ui(
                app,
                &panel,
                &initialize(app, true).map_err(|e| e.to_string())?,
            )?;
        }
    }
    reparent_on_ui(app, &v, &initialize(app, true).map_err(|e| e.to_string())?)?;
    crate::lock::guard(&state(app).menus_hidden).remove(old.label());
    let _ = old.destroy();
    if activate_returned_account {
        activate(app, &label);
    } else {
        restore_main_after_detached_close(app, &label, selected_before_close);
    }
    Ok(())
}

fn restore_main_after_detached_close(
    app: &AppHandle,
    returned_label: &str,
    previously_selected: Option<String>,
) {
    let on_main = |label: &str| {
        app.get_webview(label)
            .is_some_and(|view| view.window().label() == "main")
    };
    let selected = previously_selected
        .filter(|label| label != returned_label && on_main(label))
        .or_else(|| {
            accounts::load(app)
                .accounts
                .into_iter()
                .find_map(|account| {
                    let label = accounts::window_label(&account.id);
                    (label != returned_label && on_main(&label)).then_some(label)
                })
        })
        .unwrap_or_else(|| returned_label.to_string());

    *crate::lock::guard(&state(app).main_active) = Some(selected.clone());
    *app.state::<ActiveAccount>().lock().unwrap() = selected.clone();
    sync_menu(app, "main");
    if let (Some(window), Some(view)) = (app.get_window("main"), app.get_webview(&selected)) {
        refresh_title(app, &window, &selected);
        let _ = window.show();
        let _ = window.unminimize();
        layout(app, "main");
        let _ = window.set_focus();
        if crate::lock::guard(&state(app).panel_parent).as_deref() == Some("main") {
            if let Some(panel) = app.get_webview("settings") {
                let _ = panel.set_focus();
            }
        } else {
            let _ = view.set_focus();
        }
    }
    crate::integration::broadcast(app);
}

fn choose_remaining(app: &AppHandle, exclude: Option<&str>) {
    let current = crate::lock::guard(&state(app).main_active).clone();
    if let Some(label) = current {
        if exclude != Some(label.as_str())
            && app
                .get_webview(&label)
                .is_some_and(|v| v.window().label() == "main")
        {
            activate(app, &label);
            return;
        }
    }

    let next = accounts::load(app).accounts.into_iter().find_map(|a| {
        let label = accounts::window_label(&a.id);
        (exclude != Some(label.as_str())
            && app
                .get_webview(&label)
                .is_some_and(|v| v.window().label() == "main"))
        .then_some(label)
    });
    *crate::lock::guard(&state(app).main_active) = next.clone();
    if let Some(label) = next {
        activate(app, &label);
    } else {
        sync_menu(app, "main");
        layout(app, "main");
        if let Some(v) = app.get_webview("shell-main") {
            set_view_visible(app, &v, true);
        }
    }
}

pub fn remove_view(app: &AppHandle, id: &str) -> tauri::Result<()> {
    let label = accounts::window_label(id);
    if let Some(v) = app.get_webview(&label) {
        let owner = v.window();
        let owner_label = owner.label().to_string();
        v.close()?;
        forget_view(app, &label);
        if owner_label.starts_with("detached-") {
            let st = state(app);
            let mut panel = crate::lock::guard(&st.panel_parent);
            if panel.as_deref() == Some(owner_label.as_str()) {
                *panel = None;
            }
            drop(panel);
            let _ = owner.destroy();
        }
    }
    choose_remaining(app, None);
    Ok(())
}

/// Should an account last shown `idle` ago sleep, given the setting in hours?
fn idle_too_long(idle: std::time::Duration, hours: u32) -> bool {
    hours > 0 && idle >= std::time::Duration::from_secs(u64::from(hours) * 3600)
}

/// Unload background accounts in the main window that have not been shown for
/// `sleep_idle_hours`. Main thread. The shown account and detached windows are
/// never touched; a sleeping account is rebuilt when switched to (activate).
pub fn sleep_idle(app: &AppHandle) {
    let hours = crate::settings::load(app).sleep_idle_hours;
    if hours == 0 {
        return;
    }
    let shown = crate::lock::guard(&state(app).main_active).clone();
    for (label, view) in app.webviews() {
        if !label.starts_with("wa-")
            || view.window().label() != "main"
            || shown.as_deref() == Some(label.as_str())
        {
            continue;
        }
        let idle = crate::lock::guard(&state(app).last_seen)
            .get(&label)
            .map(|t| t.elapsed());
        if !idle.is_some_and(|idle| idle_too_long(idle, hours)) {
            continue;
        }
        if view.close().is_ok() {
            forget_view(app, &label);
            crate::dlog::log("sleep: idle account unloaded");
        }
    }
}

/// Immediately unload every background account in the main window. Main thread.
/// The shown account and detached windows stay open; sleeping accounts rebuild
/// on switch via `activate`.
pub fn sleep_inactive_now(app: &AppHandle) -> usize {
    let shown = crate::lock::guard(&state(app).main_active).clone();
    let mut unloaded = 0;
    for (label, view) in app.webviews() {
        if !label.starts_with("wa-")
            || view.window().label() != "main"
            || shown.as_deref() == Some(label.as_str())
        {
            continue;
        }
        if view.close().is_ok() {
            forget_view(app, &label);
            unloaded += 1;
            crate::dlog::log("sleep: inactive account unloaded");
        }
    }
    unloaded
}

/// What was known about a view that is gone; the next one starts afresh.
fn forget_view(app: &AppHandle, label: &str) {
    forget_view_geometry(app, label);
    crate::lock::guard(&state(app).last_seen).remove(label);
    crate::lock::guard(&state(app).fallback).remove(label);
    // A controls report still settling for this view is now moot.
    crate::lock::guard(&state(app).controls_seq).remove(label);
    crate::lock::guard(&app.state::<crate::integration::Integration>().0).remove(label);
}

/// How long to wait before bringing back a page that stopped `times` in a row.
#[cfg(any(windows, test))]
fn wait_before_reopening(times: u32) -> std::time::Duration {
    std::time::Duration::from_millis(match times {
        0 | 1 => 300,
        2 => 2_000,
        3 => 10_000,
        _ => 60_000,
    })
}

/// An account's page stopped working. WebView2 leaves it blank for good: its
/// browser has to be started again (`browser`), or only the page loaded again.
#[cfg(windows)]
pub fn page_stopped(app: &AppHandle, label: &str, browser: bool) {
    use std::time::{Duration, Instant};
    static STOPPED: Mutex<Option<HashMap<String, (Instant, u32)>>> = Mutex::new(None);
    let times = {
        let mut stopped = crate::lock::guard(&STOPPED);
        let entry = stopped
            .get_or_insert_with(HashMap::new)
            .entry(label.to_string())
            .or_insert((Instant::now(), 0));
        if entry.0.elapsed() > Duration::from_secs(600) {
            entry.1 = 0;
        }
        *entry = (Instant::now(), entry.1 + 1);
        entry.1
    };
    let (app, label) = (app.clone(), label.to_string());
    // Off this thread: the caller is a handler of the view that is replaced.
    std::thread::spawn(move || {
        std::thread::sleep(wait_before_reopening(times));
        let handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if browser {
                reopen(&handle, &label);
            } else if let Some(view) = handle.get_webview(&label) {
                let _ = view.reload();
            }
        });
    });
}

#[cfg(windows)]
fn reopen(app: &AppHandle, label: &str) {
    let account = accounts::id_from_label(label).and_then(|id| {
        let all = accounts::load(app).accounts;
        all.into_iter().find(|a| a.id == id)
    });
    // Removed meanwhile.
    let Some(account) = account else { return };
    let old = app.get_webview(label);
    let Some(parent) = old
        .as_ref()
        .map(|v| v.window())
        .or_else(|| app.get_window("main"))
    else {
        return;
    };
    if let Some(old) = old {
        let _ = old.close();
    }
    forget_view(app, label);
    match crate::window::build_account_view(app, &parent, &account) {
        Ok(view) => {
            set_view_visible(app, &view, false);
            crate::lock::guard(&state(app).last_seen)
                .insert(label.to_string(), std::time::Instant::now());
            layout(app, parent.label());
            crate::integration::broadcast(app);
            crate::dlog::log("account view: opened again");
        }
        Err(e) => {
            crate::dlog::log(&format!("account view: not opened again: {e}"));
            page_stopped(app, label, true);
        }
    }
}

const PANEL_IDLE_CLOSE: std::time::Duration = std::time::Duration::from_secs(30);

fn panel_idle_expired(
    panel_open: bool,
    closed_at: Option<std::time::Instant>,
    now: std::time::Instant,
) -> bool {
    !panel_open && closed_at.is_some_and(|at| now.saturating_duration_since(at) >= PANEL_IDLE_CLOSE)
}

fn unload_idle_panel(app: &AppHandle) {
    let panel_open = crate::lock::guard(&state(app).panel_parent).is_some();
    let closed_at = *crate::lock::guard(&state(app).panel_closed_at);
    if !panel_idle_expired(panel_open, closed_at, std::time::Instant::now()) {
        return;
    }
    *crate::lock::guard(&state(app).panel_closed_at) = None;
    if let Some(v) = app.get_webview("settings") {
        if v.close().is_ok() {
            crate::dlog::log("settings: idle panel unloaded");
        }
    }
}

pub fn open_panel(app: &AppHandle, parent: Option<&str>) -> tauri::Result<()> {
    let _health = crate::ui_health::enter("account panel");
    if !crate::lock::is_unlocked(app) {
        crate::lock::show_lock_window(app);
        return Ok(());
    }
    *crate::lock::guard(&state(app).panel_closed_at) = None;
    let owner = parent
        .and_then(|p| app.get_window(p))
        .or_else(|| {
            let label = app.state::<ActiveAccount>().lock().unwrap().clone();
            app.get_webview(&label).map(|v| v.window())
        })
        .map(Ok)
        .unwrap_or_else(|| initialize(app, false))?;
    let theme = page_theme(app, selected(app, owner.label()).as_deref());
    let encoded_theme = serde_json::to_string(&theme).expect("theme string");
    let theme_script = format!("document.documentElement.dataset.theme={encoded_theme}");
    let (init_w, init_h) = match (owner.inner_size(), owner.scale_factor()) {
        (Ok(size), Ok(scale)) if scale > 0.0 => (
            (f64::from(size.width) / scale).max(1.0),
            (f64::from(size.height) / scale).max(1.0),
        ),
        _ => (800., 600.),
    };
    let panel = if let Some(v) = app.get_webview("settings") {
        if v.window().label() != owner.label() {
            reparent_on_ui(app, &v, &owner).map_err(std::io::Error::other)?;
        }
        v
    } else {
        owner.add_child(
            WebviewBuilder::new("settings", WebviewUrl::App("index.html".into()))
                .initialization_script(crate::i18n::init_script())
                .initialization_script(crate::look::init_script(app))
                .initialization_script(if cfg!(windows) {
                    ""
                } else {
                    "window.__ZEPH_SINGLE__=true;"
                })
                .initialization_script(format!(r#"document.addEventListener("DOMContentLoaded",function(){{{theme_script}}},{{once:true}})"#))
                .data_directory(app.path().app_data_dir()?.join("management"))
                .on_navigation(crate::integration::local_url),
            tauri::LogicalPosition::new(0., 0.),
            tauri::LogicalSize::new(init_w, init_h),
        )?
    };
    prepare_view(&panel);
    set_view_visible(app, &panel, false);
    let _ = panel.eval(theme_script);
    for (l, v) in app.webviews() {
        if l.starts_with("wa-") && v.window().label() == owner.label() {
            set_view_visible(app, &v, false);
        }
    }
    *crate::lock::guard(&state(app).panel_parent) = Some(owner.label().into());
    layout(app, owner.label());
    // A worker can finish constructing a panel after a lock request.
    if !crate::lock::is_unlocked(app) {
        let _ = owner.hide();
        crate::lock::show_lock_window(app);
        return Ok(());
    }
    let _ = owner.show();
    let _ = owner.unminimize();
    let _ = owner.set_focus();
    let _ = panel.set_focus();
    Ok(())
}

pub fn close_panel(app: &AppHandle) {
    *crate::lock::guard(&state(app).panel_parent) = None;
    *crate::lock::guard(&state(app).panel_closed_at) = Some(std::time::Instant::now());
    if let Some(v) = app.get_webview("settings") {
        let parent = v.window();
        set_view_visible(app, &v, false);
        if let Some(label) = selected(app, parent.label()) {
            activate(app, &label);
        } else {
            layout(app, parent.label());
        }
        let handle = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(PANEL_IDLE_CLOSE).await;
            let ui = handle.clone();
            let _ = handle.run_on_main_thread(move || unload_idle_panel(&ui));
        });
    }
}

pub fn toggle(app: &AppHandle) {
    if !crate::lock::is_unlocked(app) {
        crate::lock::show_lock_window(app);
        return;
    }
    let label = app.state::<ActiveAccount>().lock().unwrap().clone();
    if let Some(v) = app.get_webview(&label) {
        let w = v.window();
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let c = crate::applock::load(app);
            if c.locks_on_hide_in(crate::accounts::load(app).mode) {
                crate::lock::lock_on_hide(app);
            } else {
                let _ = w.hide();
                layout(app, w.label());
            }
        } else {
            activate(app, &label);
        }
    } else {
        crate::window::show_active(app);
    }
}
/// The window that holds the account in use.
pub fn window_of_active(app: &AppHandle) -> Option<String> {
    let label = crate::lock::guard(&app.state::<ActiveAccount>()).clone();
    window_of(app, &label)
}
/// The window that holds the account asked for while the app was locked.
pub fn window_of_pending(app: &AppHandle) -> Option<String> {
    let label = crate::lock::guard(&state(app).pending).clone()?;
    window_of(app, &label)
}
fn window_of(app: &AppHandle, label: &str) -> Option<String> {
    app.get_webview(label).map(|v| v.window().label().into())
}
pub fn restore_pending(app: &AppHandle) {
    let label = crate::lock::guard(&state(app).pending).take();
    if let Some(label) = label {
        activate(app, &label);
    }
}

/// Whether an OS file drop on `label`'s view may be delivered: only the account
/// the user is looking at (selected in the visible main window, no panel over
/// it). GTK would not deliver to a hidden child anyway; this is the safety net.
#[cfg(target_os = "linux")]
pub fn drop_target(app: &AppHandle, label: &str) -> bool {
    app.get_webview(label).is_some_and(|v| {
        let parent = v.window();
        parent.is_visible().unwrap_or(false)
            && !parent.is_minimized().unwrap_or(false)
            && selected(app, parent.label()).as_deref() == Some(label)
            && crate::lock::guard(&state(app).panel_parent).as_deref() != Some(parent.label())
            && crate::lock::is_unlocked(app)
    })
}

pub fn account_focused(app: &AppHandle, label: &str) -> bool {
    app.get_webview(label).is_some_and(|v| {
        let parent = v.window();
        parent.is_visible().unwrap_or(false)
            && !parent.is_minimized().unwrap_or(false)
            && parent.is_focused().unwrap_or(false)
            && selected(app, parent.label()).as_deref() == Some(label)
            && crate::lock::guard(&state(app).panel_parent).as_deref() != Some(parent.label())
    })
}

#[cfg(test)]
mod sleep_tests {
    use super::{
        chrome_layout, idle_too_long, panel_idle_expired, should_accept_fallback,
        should_hide_native_menu, should_show_shell, takes_main_slot, wait_before_reopening,
        ChromeLayout, NavStyle, PANEL_IDLE_CLOSE,
    };
    use std::time::Duration;

    #[test]
    fn an_account_built_in_the_background_leaves_the_startup_picker_alone() {
        // Two accounts, picker on: the second is built ~15 s later, hidden.
        assert!(!takes_main_slot(true, true));
        // No picker: the first account opened fills the empty slot.
        assert!(takes_main_slot(true, false));
        // A chosen account is never replaced.
        assert!(!takes_main_slot(false, false));
        assert!(!takes_main_slot(false, true));
    }

    #[test]
    fn a_page_that_keeps_stopping_is_opened_again_less_often() {
        let waits: Vec<_> = (1..6).map(wait_before_reopening).collect();
        assert!(waits[0].as_millis() < 1000);
        assert!(waits.windows(2).all(|w| w[0] <= w[1]));
        assert_eq!(waits[4].as_secs(), 60);
    }

    #[test]
    fn sleeps_only_when_enabled_and_idle_long_enough() {
        assert!(!idle_too_long(Duration::from_secs(10 * 3600), 0));
        assert!(!idle_too_long(Duration::from_secs(3599), 1));
        assert!(idle_too_long(Duration::from_secs(3600), 1));
    }

    #[test]
    fn shell_visibility_avoids_startup_and_panel_overlap() {
        // Hidden or covered by Settings panel -> never show shell.
        assert!(!should_show_shell(false, false, false, 0));
        assert!(!should_show_shell(true, true, false, 48));
        // Active account with no top bar needed -> shell stays hidden.
        assert!(!should_show_shell(true, false, true, 0));
        // No active account (picker) or fallback top bar needed -> show shell.
        assert!(should_show_shell(true, false, false, 0));
        assert!(should_show_shell(true, false, true, 48));
    }

    #[test]
    fn chrome_layout_computes_bounds_for_every_style_and_scale() {
        assert_eq!(
            chrome_layout("main", NavStyle::Rail, false, false, 1100, 800, 1.0),
            ChromeLayout {
                shell_mode: "picker",
                show_shell_chrome: true,
                shell_rect: (0, 0, 1100, 800),
                account_rect: (0, 0, 1100, 800),
            }
        );
        assert_eq!(
            chrome_layout("main", NavStyle::Minimal, true, false, 1100, 800, 1.0),
            ChromeLayout {
                shell_mode: "fallback",
                show_shell_chrome: false,
                shell_rect: (0, 0, 1100, 1),
                account_rect: (0, 0, 1100, 800),
            }
        );
        assert_eq!(
            chrome_layout("main", NavStyle::Minimal, true, true, 1100, 800, 1.0),
            ChromeLayout {
                shell_mode: "fallback",
                show_shell_chrome: true,
                shell_rect: (0, 0, 1100, 48),
                account_rect: (0, 48, 1100, 752),
            }
        );
        assert_eq!(
            chrome_layout("main", NavStyle::Top, true, false, 1100, 800, 1.25),
            ChromeLayout {
                shell_mode: "top",
                show_shell_chrome: true,
                shell_rect: (0, 0, 1100, 55),
                account_rect: (0, 55, 1100, 745),
            }
        );
        assert_eq!(
            chrome_layout("main", NavStyle::Rail, true, false, 1100, 800, 1.25),
            ChromeLayout {
                shell_mode: "rail",
                show_shell_chrome: true,
                shell_rect: (0, 0, 73, 800),
                account_rect: (73, 0, 1027, 800),
            }
        );
        assert_eq!(
            chrome_layout("detached-1", NavStyle::Rail, true, true, 1000, 760, 1.0),
            ChromeLayout {
                shell_mode: "fallback",
                show_shell_chrome: false,
                shell_rect: (0, 0, 1000, 1),
                account_rect: (0, 0, 1000, 760),
            }
        );
    }

    #[test]
    fn fallback_ignores_hidden_minimized_or_locked_unmount_reports() {
        assert!(!should_accept_fallback(false, false, false, true));
        assert!(!should_accept_fallback(false, true, true, true));
        assert!(!should_accept_fallback(false, true, false, false));
        assert!(should_accept_fallback(false, true, false, true));
        assert!(should_accept_fallback(true, false, true, false));
    }

    #[test]
    fn main_window_hides_redundant_native_menu_bar() {
        assert!(should_hide_native_menu("main", false));
        assert!(should_hide_native_menu("main", true));
        assert!(should_hide_native_menu("detached-1", false));
        assert!(!should_hide_native_menu("detached-1", true));
    }

    #[test]
    fn panel_idle_expired_waits_until_closed_for_full_window() {
        let t0 = std::time::Instant::now();
        assert!(!panel_idle_expired(true, Some(t0), t0 + PANEL_IDLE_CLOSE));
        assert!(!panel_idle_expired(false, None, t0 + PANEL_IDLE_CLOSE));
        assert!(!panel_idle_expired(
            false,
            Some(t0),
            t0 + PANEL_IDLE_CLOSE - std::time::Duration::from_millis(1)
        ));
        assert!(panel_idle_expired(false, Some(t0), t0 + PANEL_IDLE_CLOSE));
    }
}
