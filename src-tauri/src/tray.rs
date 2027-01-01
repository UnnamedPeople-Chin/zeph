#[derive(Debug, PartialEq, Eq)]
pub enum BadgeState {
    Clear,
    Count(u32),
}

/// Decide what the tray should show for a given unread count.
pub fn badge_state(count: u32) -> BadgeState {
    if count == 0 {
        BadgeState::Clear
    } else {
        BadgeState::Count(count)
    }
}

use crate::accounts::{self, UnreadMap};
use crate::i18n::{tr, trf};
use tauri::{
    image::Image,
    menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager,
};

// macOS menu-bar items are expected to be *template* images: a monochrome
// silhouette that AppKit tints for the current appearance (black on a light menu
// bar, white on a dark one). Our green app mark is the one thing up there that
// doesn't follow the system, so macOS gets its own pair of assets — generated
// from the same app-icon.svg by `scripts/make-tray-template.mjs`. Windows and
// Linux tray areas have no such convention and keep the colour icon.
#[cfg(target_os = "macos")]
const ICON_NORMAL: &[u8] = include_bytes!("../icons/tray-macos-template.png");
#[cfg(target_os = "macos")]
const ICON_UNREAD: &[u8] = include_bytes!("../icons/tray-macos-template-unread.png");

/// The tray image, in the logo colour chosen in Settings (macOS: the template),
/// at the size the tray shows.
#[allow(unused_variables)]
fn icon(app: &AppHandle, unread: bool) -> tauri::Result<Image<'static>> {
    #[cfg(target_os = "macos")]
    let bytes = if unread { ICON_UNREAD } else { ICON_NORMAL };
    #[cfg(not(target_os = "macos"))]
    let bytes = crate::look::tray_png(&crate::settings::load(app), unread);
    Ok(crate::appicon::small(Image::from_bytes(bytes)?))
}

/// Set the tray icon using macOS template tinting where appropriate.
fn set_tray_icon(tray: &tauri::tray::TrayIcon, icon: Image<'static>) {
    #[cfg(target_os = "macos")]
    let _ = tray.set_icon_templated(Some(icon));
    #[cfg(not(target_os = "macos"))]
    let _ = tray.set_icon(Some(icon));
}

/// Scale factor for converting a tray-event rect into physical px.
#[cfg(target_os = "macos")]
fn app_scale(app: &AppHandle) -> f64 {
    let label = app
        .try_state::<crate::accounts::ActiveAccount>()
        .and_then(|a| a.lock().ok().map(|g| g.clone()));
    if let Some(w) = label.as_deref().and_then(|l| app.get_webview_window(l)) {
        if let Ok(s) = w.scale_factor() {
            return s;
        }
    }
    app.webview_windows()
        .values()
        .next()
        .and_then(|w| w.scale_factor().ok())
        .unwrap_or(1.0)
}

pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let tray = TrayIconBuilder::with_id("main-tray");
    // Placeholder menu; rebuild_menu fills in the per-account items at startup.
    // Windows has none: a right click opens Zeph's own (mode_menu.rs).
    #[cfg(not(windows))]
    let tray = tray.menu(&MenuBuilder::new(app).build()?);
    #[cfg(target_os = "macos")]
    let tray = tray.icon_templated(icon(app, false)?);
    #[cfg(not(target_os = "macos"))]
    let tray = tray.icon(icon(app, false)?);
    tray.tooltip("WhatsApp")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| act(app, event.id().as_ref()))
        .on_tray_icon_event(|tray, event| {
            #[cfg(windows)]
            if let TrayIconEvent::Click {
                button: MouseButton::Right,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = &event
            {
                let at = (position.x as i32, position.y as i32);
                crate::mode_menu::open_tray(tray.app_handle(), at);
            }
            // Note: Linux does not deliver left-click tray events; use the menu there.
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = &event
            {
                // macOS, menu-bar mode on: the tray icon toggles the
                // panel, anchored under this icon.
                #[cfg(target_os = "macos")]
                if crate::menubar::enabled(tray.app_handle()) {
                    if let TrayIconEvent::Click { rect, .. } = event {
                        // The rect is a logical-or-physical enum; the active
                        // window's scale factor resolves it to physical px.
                        let scale = app_scale(tray.app_handle());
                        let pos = rect.position.to_physical::<f64>(scale);
                        let size = rect.size.to_physical::<f64>(scale);
                        crate::menubar::tray_click(
                            tray.app_handle(),
                            Some((pos.x, pos.y, size.width, size.height)),
                        );
                    }
                    return;
                }
                crate::window::show_active(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Do what a menu item says, by its id.
pub fn act(app: &AppHandle, id: &str) {
    // While locked, every menu action except Relaunch and Quit just (re)shows the lock screen.
    if !crate::lock::is_unlocked(app) && !matches!(id, "relaunch" | "quit") {
        crate::lock::show_lock_window(app);
        return;
    }
    if let Some(mode) = id.strip_prefix("mode:").and_then(accounts::Mode::parse) {
        if let Err(e) = crate::window::apply_mode(app, mode) {
            crate::dlog::log(&format!("tray: mode not saved: {e}"));
        }
        return;
    }
    if let Some(acct_id) = id.strip_prefix("acct:") {
        // In menu-bar-only mode show_account opens it as a panel.
        crate::window::show_account(app, &accounts::window_label(acct_id));
        return;
    }
    match id {
        "accounts" => crate::update_service::open_section(app, "#sec-contas"),
        "settings" => crate::window::open_settings_window(app),
        "update" => crate::update_service::open_updates(app),
        "reload" => {
            if let Some(active) = app.try_state::<crate::accounts::ActiveAccount>() {
                let label = crate::lock::guard(&active).clone();
                if let Some(w) = app.get_webview(&label) {
                    let _ = w.eval("window.location.reload()");
                }
            }
        }
        "lock" => crate::lock::lock_now(app),
        "relaunch" => crate::commands::relaunch(app),
        "quit" => {
            // Restore panel geometry before window state is saved.
            #[cfg(target_os = "macos")]
            crate::menubar::restore_all(app);
            app.exit(0)
        }
        _ => {}
    }
}

/// Settings… (Cmd+,) in the macOS app menu, where Mac users look for it. It has
/// the tray item's id: the tray's handler receives every menu event, so both
/// open Settings the same way, lock included.
#[cfg(target_os = "macos")]
fn settings_in_app_menu(app: &AppHandle) -> tauri::Result<()> {
    let Some(items) = app.menu().map(|menu| menu.items()).transpose()? else {
        return Ok(());
    };
    let Some(app_menu) = items.first().and_then(|item| item.as_submenu()) else {
        return Ok(());
    };
    let text = format!("{}…", tr("Configurações"));
    if let Some(item) = app_menu.get("settings") {
        return item
            .as_menuitem()
            .map_or(Ok(()), |item| item.set_text(text));
    }
    let settings = MenuItemBuilder::with_id("settings", text)
        .accelerator("Cmd+,")
        .build(app)?;
    let separator = tauri::menu::PredefinedMenuItem::separator(app)?;
    // After About and its separator.
    app_menu.insert_items(&[&settings, &separator], 2)
}

/// Rebuild the tray menu after something it shows has changed. Windows draws its
/// own each time it opens.
pub fn rebuild_menu(app: &AppHandle) {
    #[cfg(target_os = "macos")]
    if let Err(e) = settings_in_app_menu(app) {
        crate::dlog::log(&format!("menu: Settings not added: {e}"));
    }
    #[cfg(windows)]
    let _ = app;
    #[cfg(not(windows))]
    if let (Some(tray), Ok(menu)) = (app.tray_by_id("main-tray"), system_menu(app)) {
        let _ = tray.set_menu(Some(menu));
    }
}

/// One `acct:<id>` item per account showing `name (n)`, then the static
/// `Mode / Accounts… / Settings / Reload account / [Update to X] / [Lock now] /
/// Relaunch / Quit`.
pub fn system_menu(app: &AppHandle) -> tauri::Result<tauri::menu::Menu<tauri::Wry>> {
    let item = |id: &str, text: &str| MenuItemBuilder::with_id(id, text).build(app);
    let f = accounts::load(app);
    // A snapshot: update_badge and others lock the map again.
    let counts = crate::lock::guard(&app.state::<UnreadMap>()).clone();
    let mut accts = f.accounts.clone();
    accts.sort_by_key(|a| a.order);

    let mut menu = MenuBuilder::new(app);
    for a in &accts {
        let unread = crate::unread::visible(counts.get(&a.id).copied().unwrap_or(0));
        let label = if unread > 0 {
            format!("{} ({})", a.name, unread)
        } else {
            a.name.clone()
        };
        menu = menu.item(&item(&format!("acct:{}", a.id), &label)?);
    }
    let mut modes = SubmenuBuilder::new(app, trf("Modo: {0}", &[&tr(f.mode.name())]));
    for mode in &mode_items(app, f.mode)? {
        modes = modes.item(mode);
    }
    menu = menu
        .separator()
        .item(&modes.build()?)
        .item(&item("accounts", &tr("Contas…"))?)
        .item(&item("settings", &tr("Configurações"))?)
        .item(&item("reload", &tr("Recarregar conta"))?);
    if let Some(version) = crate::update_service::available_version() {
        menu = menu.item(&item("update", &trf("Atualizar para {0}", &[&version]))?);
    }
    menu = menu.separator();
    if crate::applock::load(app).is_active() {
        menu = menu.item(&item("lock", &tr("Bloquear agora"))?);
    }
    menu.item(&item("relaunch", &tr("Reiniciar o app"))?)
        .item(&item("quit", &tr("Sair"))?)
        .build()
}

/// One checkable item per mode, the current one checked. Their ids are
/// `mode:<name>`, handled by the tray's menu event handler, which Tauri calls
/// for every menu, the account bar's pop-up on macOS and Linux included.
pub fn mode_items(
    app: &AppHandle,
    current: accounts::Mode,
) -> tauri::Result<Vec<CheckMenuItem<tauri::Wry>>> {
    accounts::Mode::ALL
        .into_iter()
        .map(|m| {
            CheckMenuItemBuilder::with_id(format!("mode:{}", m.as_str()), tr(m.name()))
                .checked(m == current)
                .build(app)
        })
        .collect()
}

/// Show or hide the menu-bar icon (macOS, issue #44). Elsewhere the tray icon
/// stays: on Windows and Linux it is the only way back to a hidden window,
/// while macOS always has the Dock icon (see `RunEvent::Reopen` in lib.rs).
#[allow(unused_variables)]
pub fn apply_visibility(app: &AppHandle, visible: bool) {
    #[cfg(target_os = "macos")]
    if let Some(tray) = app.tray_by_id("main-tray") {
        let _ = tray.set_visible(visible);
    }
}

/// Redraw the tray from the stored unread counts (its colour or the "show
/// unread" setting changed).
pub fn refresh_badge(app: &AppHandle) {
    let total = {
        let state = app.state::<UnreadMap>();
        let map = crate::lock::guard(&state);
        accounts::aggregate_unread(&map)
    };
    update_badge(app, total);
}

/// Update the tray to reflect the current (aggregate) unread count.
pub fn update_badge(app: &AppHandle, count: u32) {
    let count = crate::unread::visible(count);
    crate::badge::set(app, count);
    let Some(tray) = app.tray_by_id("main-tray") else {
        return;
    };
    match badge_state(count) {
        BadgeState::Clear => {
            let _ = tray.set_title(None::<String>);
            let _ = tray.set_tooltip(Some("WhatsApp"));
            if let Ok(icon) = icon(app, false) {
                set_tray_icon(&tray, icon);
            }
        }
        BadgeState::Count(c) => {
            let _ = tray.set_title(Some(c.to_string()));
            let _ = tray.set_tooltip(Some(trf("{0} conversas não lidas — WhatsApp", &[&c])));
            if let Ok(icon) = icon(app, true) {
                set_tray_icon(&tray, icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{badge_state, BadgeState};

    #[test]
    fn zero_is_clear() {
        assert_eq!(badge_state(0), BadgeState::Clear);
    }

    #[test]
    fn positive_is_count() {
        assert_eq!(badge_state(1), BadgeState::Count(1));
        assert_eq!(badge_state(42), BadgeState::Count(42));
    }
}
