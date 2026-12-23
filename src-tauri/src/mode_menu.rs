//! Zeph's own menus: the modes of the account bar (Normal, Focus, Work,
//! Personal), and the menu of the tray icon (tray-menu.html).
//!
//! On Windows it is a small window of Zeph's own (mode-menu.html): the system's
//! menu has no room for an icon or an explanation and cannot follow Settings ->
//! Look. macOS and Linux keep the system's menu.

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Webview};

pub const LABEL: &str = "mode-menu";

/// The button that opens the menu, in the CSS pixels of the account bar.
#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Anchor {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    /// The bar is the side rail: open next to the button, not under it.
    beside: bool,
    /// Opened with the keyboard: show where the focus is from the start.
    keyboard: bool,
    /// The button of the extensions, not the one of the mode.
    #[serde(default)]
    extensions: bool,
}

/// How the page came out, for the window around it.
#[derive(Debug, Clone, Copy, Deserialize)]
#[cfg_attr(not(windows), allow(dead_code))]
pub struct Page {
    height: f64,
    background: [u8; 3],
    border: [u8; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
struct Area {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

/// Top left corner of a menu of `size`: under the button or beside it, inside
/// the app's `window` where it fits and always inside the `screen`.
#[cfg(any(windows, test))]
fn place(
    button: Area,
    size: (i32, i32),
    window: Area,
    screen: Area,
    beside: bool,
    gap: i32,
) -> (i32, i32) {
    let within = |v: i32, len: i32, start: i32, total: i32| v.min(start + total - len).max(start);
    let (w, h) = size;
    let (x, y) = if beside {
        let right = button.x + button.w + gap;
        let fits = right + w <= screen.x + screen.w;
        let x = if fits { right } else { button.x - gap - w };
        (x, button.y + button.h - h)
    } else {
        let x = if w + 2 * gap <= window.w {
            within(button.x, w, window.x + gap, window.w - 2 * gap)
        } else {
            button.x
        };
        let below = button.y + button.h + gap;
        let fits = below + h <= screen.y + screen.h;
        (x, if fits { below } else { button.y - gap - h })
    };
    (
        within(x, w, screen.x, screen.w),
        within(y, h, screen.y, screen.h),
    )
}

/// Top left corner of the tray's menu: it opens from the pointer, away from the
/// nearer edge of the `screen`, and stays off the taskbar.
#[cfg(any(windows, test))]
fn place_at(point: (i32, i32), size: (i32, i32), screen: Area, gap: i32) -> (i32, i32) {
    let (w, h) = size;
    let x = if point.0 + w + gap <= screen.x + screen.w {
        point.0
    } else {
        point.0 - w
    };
    let y = if point.1 > screen.y + screen.h / 2 {
        point.1 - h
    } else {
        point.1
    };
    let within = |v: i32, len: i32, start: i32, total: i32| {
        v.min(start + total - len - gap).max(start + gap)
    };
    (
        within(x, w, screen.x, screen.w),
        within(y, h, screen.y, screen.h),
    )
}

/// The bar has nowhere to show an error, so it goes to the log.
fn logged<T>(step: &str, result: Result<T, String>) -> Result<T, String> {
    if let Err(e) = &result {
        crate::dlog::log(&format!("mode menu: could not {step}: {e}"));
    }
    result
}

/// Open the menu, or close it when it is open. True when it is Zeph's own, which
/// reports back with `modeMenuClosed` in the bar.
#[tauri::command]
pub async fn open_mode_menu(
    window: Webview,
    app: AppHandle,
    anchor: Anchor,
) -> Result<bool, String> {
    crate::integration::local(&window, &app)?;
    if anchor.extensions && !crate::extensions::in_bar(&app) {
        return Ok(false);
    }
    logged("open", imp::open(&window, &app, anchor))
}

/// The page has drawn itself: size the window to it, place it and show it.
#[tauri::command]
pub async fn mode_menu_ready(window: Webview, app: AppHandle, page: Page) -> Result<(), String> {
    own(&window)?;
    logged("show", imp::ready(&app, page))
}

/// Close the menu and give the focus back to the account bar.
#[tauri::command]
pub async fn close_mode_menu(window: Webview, app: AppHandle) -> Result<(), String> {
    own(&window)?;
    imp::close(&app, true);
    Ok(())
}

/// One of the menus. The tray's also opens while Zeph is locked.
fn own(window: &Webview) -> Result<(), String> {
    if window.label() == LABEL && crate::integration::trusted_local(window) {
        Ok(())
    } else {
        Err("forbidden".into())
    }
}

/// What the tray's menu shows. While Zeph is locked, only that.
#[derive(Default, Serialize)]
pub struct TrayState {
    locked: bool,
    accounts: Vec<crate::commands::AccountView>,
    active: Option<String>,
    mode: Option<crate::accounts::Mode>,
    /// The app lock is set up.
    lock: bool,
    update: Option<String>,
}

#[tauri::command]
pub async fn tray_menu_state(window: Webview, app: AppHandle) -> Result<TrayState, String> {
    own(&window)?;
    if !crate::lock::is_unlocked(&app) {
        return Ok(TrayState {
            locked: true,
            ..TrayState::default()
        });
    }
    let active = crate::sessions::selected(&app, "main");
    Ok(TrayState {
        locked: false,
        accounts: crate::commands::account_views(&app),
        active: active.and_then(|label| crate::accounts::id_from_label(&label).map(str::to_owned)),
        mode: Some(crate::accounts::load(&app).mode),
        lock: crate::applock::load(&app).is_active(),
        update: crate::update_service::available_version(),
    })
}

/// A row of the tray's menu was pressed. `tray::act` checks the lock.
#[tauri::command]
pub async fn tray_menu_pick(window: Webview, app: AppHandle, id: String) -> Result<(), String> {
    own(&window)?;
    imp::close(&app, false);
    let ui = app.clone();
    app.run_on_main_thread(move || crate::tray::act(&ui, &id))
        .map_err(|e| e.to_string())
}

/// Right click on the tray icon, at this point of the screen. If Zeph's own menu
/// cannot open, the system's does: Quit must always be within reach.
#[cfg(windows)]
pub fn open_tray(app: &AppHandle, at: (i32, i32)) {
    let app = app.clone();
    // Building a window inside an event handler deadlocks WebView2.
    tauri::async_runtime::spawn_blocking(move || {
        if logged("open for the tray", imp::open_tray(&app, at)).is_err() {
            let ui = app.clone();
            let _ = app.run_on_main_thread(move || {
                use tauri::Manager;
                if let (Some(w), Ok(menu)) = (ui.get_window("main"), crate::tray::system_menu(&ui))
                {
                    let _ = w.popup_menu(&menu);
                }
            });
        }
    });
}

pub use imp::{close, opener, ModeMenu};

#[cfg(windows)]
mod imp {
    use super::{place, place_at, Anchor, Area, Page, LABEL};
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use tauri::{
        window::Color, AppHandle, Manager, PhysicalPosition, PhysicalSize, Webview, WebviewUrl,
        WebviewWindow, WebviewWindowBuilder,
    };

    const WIDTH: f64 = 312.0;
    const TRAY_WIDTH: f64 = 296.0;
    const GAP: f64 = 6.0;

    #[derive(Default)]
    pub struct ModeMenu(Mutex<State>);
    #[derive(Default)]
    struct State {
        /// The window whose bar opened the menu. None for the tray's.
        parent: String,
        /// Where the tray icon was clicked.
        tray: Option<(i32, i32)>,
        button: Option<(Area, bool)>,
        extensions: bool,
        shown: bool,
        refocus: bool,
        closed: Option<Instant>,
    }

    /// The window to act on for a request from `view`: its own, or for the menu
    /// the one it was opened from.
    pub fn opener(app: &AppHandle, view: &Webview) -> String {
        if view.label() == LABEL {
            crate::lock::guard(&app.state::<ModeMenu>().0)
                .parent
                .clone()
        } else {
            view.window().label().to_string()
        }
    }

    pub fn open(view: &Webview, app: &AppHandle, anchor: Anchor) -> Result<bool, String> {
        let state = app.state::<ModeMenu>();
        if app.get_webview_window(LABEL).is_some() {
            if crate::lock::guard(&state.0).extensions == anchor.extensions {
                close(app, true);
                return Ok(false);
            }
            // From one button straight to the other.
            let_go(app);
        }
        let parent = view.window();
        {
            let mut s = crate::lock::guard(&state.0);
            // The press on the button took the focus and closed the menu: the
            // click that follows must not open it again.
            if s.extensions == anchor.extensions
                && s.closed
                    .is_some_and(|t| t.elapsed() < Duration::from_millis(250))
            {
                return Ok(false);
            }
            let scale = parent.scale_factor().map_err(|e| e.to_string())?;
            let (outer, inner) = (
                parent.inner_position().map_err(|e| e.to_string())?,
                view.position().map_err(|e| e.to_string())?,
            );
            let px = |v: f64| (v * scale).round() as i32;
            let button = Area {
                x: outer.x + inner.x + px(anchor.x),
                y: outer.y + inner.y + px(anchor.y),
                w: px(anchor.width),
                h: px(anchor.height),
            };
            *s = State {
                parent: parent.label().to_string(),
                button: Some((button, anchor.beside)),
                extensions: anchor.extensions,
                ..State::default()
            };
        }
        let theme = crate::sessions::bar_theme(app, parent.label());
        let owner = parent.hwnd().map_err(|e| e.to_string())?;
        let (page, title) = if anchor.extensions {
            ("extensions-menu.html", "Extensões")
        } else {
            ("mode-menu.html", "Modo")
        };
        build(app, page, &theme, anchor.keyboard, WIDTH, |b| {
            b.owner_raw(owner).title(crate::i18n::tr(title))
        })?;
        Ok(true)
    }

    /// The click took the focus from a menu that was open: wait until it is gone.
    fn let_go(app: &AppHandle) {
        let start = Instant::now();
        while app.get_webview_window(LABEL).is_some() && start.elapsed() < Duration::from_secs(3) {
            close(app, false);
            std::thread::sleep(Duration::from_millis(20));
        }
        if start.elapsed() > Duration::from_millis(300) {
            crate::dlog::log(&format!(
                "mode menu: the last one took {} ms to close",
                start.elapsed().as_millis()
            ));
        }
    }

    pub fn open_tray(app: &AppHandle, at: (i32, i32)) -> Result<(), String> {
        // One click at a time: a second one may come while the first still opens.
        static OPENING: Mutex<()> = Mutex::new(());
        let _one = crate::lock::guard(&OPENING);
        let_go(app);
        *crate::lock::guard(&app.state::<ModeMenu>().0) = State {
            tray: Some(at),
            ..State::default()
        };
        let theme = crate::sessions::bar_theme(app, "main");
        // Above the taskbar and its flyout, as the system's menu is.
        build(app, "tray-menu.html", &theme, false, TRAY_WIDTH, |b| {
            b.always_on_top(true).title("Zeph")
        })
    }

    type Builder<'a> = WebviewWindowBuilder<'a, tauri::Wry, AppHandle>;

    /// The hidden window; its page calls `ready` once it is drawn.
    fn build<'a>(
        app: &'a AppHandle,
        page: &str,
        theme: &str,
        keyboard: bool,
        width: f64,
        more: impl FnOnce(Builder<'a>) -> Builder<'a>,
    ) -> Result<(), String> {
        let start = format!(
            "document.documentElement.dataset.theme={theme:?};document.documentElement.toggleAttribute('data-keys',{keyboard});"
        );
        let data = app
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("management");
        let menu = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App(page.into()))
            .initialization_script(crate::i18n::init_script())
            .initialization_script(crate::look::init_script(app))
            .initialization_script(start)
            .data_directory(data)
            .on_navigation(crate::integration::local_url)
            .inner_size(width, 260.0)
            .resizable(false)
            .decorations(false)
            .shadow(true)
            .skip_taskbar(true)
            .visible(false);
        let menu = more(menu).build().map_err(|e| e.to_string())?;
        let app = app.clone();
        menu.clone().on_window_event(move |event| match event {
            tauri::WindowEvent::Focused(false) => {
                // Asked once the focus has arrived where it is going, and never
                // destroying a window from inside its own event.
                let (app, menu) = (app.clone(), menu.clone());
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(Duration::from_millis(60)).await;
                    let ui = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        if left(&ui, &menu) {
                            close(&ui, false);
                        }
                    });
                });
            }
            tauri::WindowEvent::Destroyed => closed(&app),
            _ => {}
        });
        Ok(())
    }

    /// Whether the focus went to another window, not from the frame to its page.
    /// For the thread that owns Zeph's windows: with the focus in another app it
    /// has no active window at all.
    fn left(app: &AppHandle, menu: &WebviewWindow) -> bool {
        // SAFETY: reads one handle, no arguments.
        let active = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow() };
        crate::lock::guard(&app.state::<ModeMenu>().0).shown
            && menu.hwnd().is_ok_and(|own| own.0 != active.0)
    }

    pub fn ready(app: &AppHandle, page: Page) -> Result<(), String> {
        let (Some(menu), state) = (app.get_webview_window(LABEL), app.state::<ModeMenu>()) else {
            return Ok(());
        };
        let (parent, button, tray) = {
            let s = crate::lock::guard(&state.0);
            (s.parent.clone(), s.button, s.tray)
        };
        let of = |m: &tauri::Monitor| {
            let a = m.work_area();
            Area {
                x: a.position.x,
                y: a.position.y,
                w: a.size.width as i32,
                h: a.size.height as i32,
            }
        };
        let run = || -> tauri::Result<()> {
            if let Some(at) = tray {
                let m = match app.monitor_from_point(at.0 as f64, at.1 as f64)? {
                    Some(m) => m,
                    None => app.primary_monitor()?.ok_or(tauri::Error::WindowNotFound)?,
                };
                let (scale, screen) = (m.scale_factor(), of(&m));
                let gap = (GAP * scale).round() as i32;
                let size = PhysicalSize::new(
                    (TRAY_WIDTH * scale).round() as u32,
                    ((page.height.max(40.0) * scale).ceil() as i32).min(screen.h - 2 * gap) as u32,
                );
                let (x, y) = place_at(at, (size.width as i32, size.height as i32), screen, gap);
                // Windows counts the invisible frame around the window in its position.
                let frame = (menu.outer_size()?.width - menu.inner_size()?.width) as i32 / 2;
                return show(app, &menu, (x - frame, y), size, page);
            }
            let (button, beside) = button.ok_or(tauri::Error::WindowNotFound)?;
            let parent = app
                .get_window(&parent)
                .ok_or(tauri::Error::WindowNotFound)?;
            let scale = parent.scale_factor()?;
            let size = PhysicalSize::new(
                (WIDTH * scale).round() as u32,
                (page.height.clamp(40.0, 800.0) * scale).ceil() as u32,
            );
            let (at, inner) = (parent.inner_position()?, parent.inner_size()?);
            let window = Area {
                x: at.x,
                y: at.y,
                w: inner.width as i32,
                h: inner.height as i32,
            };
            let screen = parent.current_monitor()?.map_or(window, |m| of(&m));
            let at = place(
                button,
                (size.width as i32, size.height as i32),
                window,
                screen,
                beside,
                (GAP * scale).round() as i32,
            );
            show(app, &menu, at, size, page)
        };
        run().map_err(|e| e.to_string())
    }

    fn show(
        app: &AppHandle,
        menu: &WebviewWindow,
        (x, y): (i32, i32),
        size: PhysicalSize<u32>,
        page: Page,
    ) -> tauri::Result<()> {
        // The position first: on a screen of another scale it resizes the window.
        menu.set_position(PhysicalPosition::new(x, y))?;
        menu.set_size(size)?;
        let [r, g, b] = page.background;
        menu.set_background_color(Some(Color(r, g, b, 255)))?;
        frame(app, menu, page.border);
        menu.show()?;
        crate::lock::guard(&app.state::<ModeMenu>().0).shown = true;
        menu.set_focus()?;
        let view: &Webview = menu.as_ref();
        view.set_focus()
    }

    /// Windows 11's own corners and shadow, with a border in Zeph's colour.
    /// Older builds ignore both.
    fn frame(app: &AppHandle, menu: &WebviewWindow, [r, g, b]: [u8; 3]) {
        use windows::Win32::Graphics::Dwm::{
            DwmSetWindowAttribute, DWMWA_BORDER_COLOR, DWMWA_WINDOW_CORNER_PREFERENCE,
            DWMWCP_DONOTROUND, DWMWCP_ROUND,
        };
        let Ok(hwnd) = menu.hwnd() else { return };
        let square = crate::settings::load(app).backdrop == "pixel";
        let corner = if square {
            DWMWCP_DONOTROUND.0
        } else {
            DWMWCP_ROUND.0
        } as u32;
        let border = u32::from_le_bytes([r, g, b, 0]);
        for (attribute, value) in [
            (DWMWA_WINDOW_CORNER_PREFERENCE, corner),
            (DWMWA_BORDER_COLOR, border),
        ] {
            // SAFETY: `hwnd` is a live top-level window and both attributes take a
            // pointer to four bytes, which outlive the call.
            unsafe {
                let _ = DwmSetWindowAttribute(hwnd, attribute, (&value as *const u32).cast(), 4);
            }
        }
    }

    pub fn close(app: &AppHandle, refocus: bool) {
        let Some(menu) = app.get_webview_window(LABEL) else {
            return;
        };
        crate::lock::guard(&app.state::<ModeMenu>().0).refocus = refocus;
        let _ = menu.destroy();
    }

    fn closed(app: &AppHandle) {
        let (parent, refocus) = {
            let state = app.state::<ModeMenu>();
            let mut s = crate::lock::guard(&state.0);
            s.shown = false;
            s.closed = Some(Instant::now());
            (s.parent.clone(), s.refocus)
        };
        for (label, view) in app.webviews() {
            if label.starts_with("shell-") && view.window().label() == parent {
                let _ = view.eval("window.modeMenuClosed&&window.modeMenuClosed()");
                if refocus && crate::lock::is_unlocked(app) {
                    let _ = view.set_focus();
                }
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{Anchor, Page};
    use tauri::{AppHandle, Webview};

    #[derive(Default)]
    pub struct ModeMenu {}

    pub fn opener(_app: &AppHandle, view: &Webview) -> String {
        view.window().label().to_string()
    }

    /// Pops up at the pointer.
    pub fn open(view: &Webview, app: &AppHandle, _anchor: Anchor) -> Result<bool, String> {
        let (window, handle) = (view.window(), app.clone());
        app.run_on_main_thread(move || {
            let mode = crate::accounts::load(&handle).mode;
            let Ok(items) = crate::tray::mode_items(&handle, mode) else {
                return;
            };
            let refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = items
                .iter()
                .map(|i| i as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
                .collect();
            if let Ok(menu) = tauri::menu::Menu::with_items(&handle, &refs) {
                let _ = window.popup_menu(&menu);
            }
        })
        .map_err(|e| e.to_string())?;
        Ok(false)
    }

    pub fn ready(_app: &AppHandle, _page: Page) -> Result<(), String> {
        Ok(())
    }

    pub fn close(_app: &AppHandle, _refocus: bool) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0,
        y: 0,
        w: 1920,
        h: 1040,
    };
    const WINDOW: Area = Area {
        x: 100,
        y: 100,
        w: 1000,
        h: 700,
    };
    const MENU: (i32, i32) = (312, 260);

    fn button(x: i32, y: i32) -> Area {
        Area { x, y, w: 32, h: 32 }
    }

    #[test]
    fn opens_under_the_button_and_stays_in_the_window() {
        let at = |x| place(button(x, 106), MENU, WINDOW, SCREEN, false, 6);
        assert_eq!(at(300), (300, 144));
        // The buttons on the right: the menu ends inside the window.
        assert_eq!(at(1000), (100 + 1000 - 6 - 312, 144));
    }

    #[test]
    fn opens_beside_the_rail_and_ends_with_the_button() {
        assert_eq!(
            place(button(110, 700), MENU, WINDOW, SCREEN, true, 6),
            (148, 472)
        );
        // A rail at the right edge of the screen opens to the left.
        assert_eq!(
            place(button(1880, 700), MENU, WINDOW, SCREEN, true, 6),
            (1562, 472)
        );
    }

    #[test]
    fn the_tray_menu_opens_from_the_pointer_and_stays_off_the_taskbar() {
        let size = (296, 420);
        // The flyout over a taskbar at the bottom, then the taskbar itself.
        assert_eq!(place_at((1500, 950), size, SCREEN, 6), (1500, 530));
        assert_eq!(place_at((1500, 1060), size, SCREEN, 6), (1500, 614));
        // No room on the right; a taskbar at the top.
        assert_eq!(place_at((1900, 950), size, SCREEN, 6), (1604, 530));
        let below = Area { y: 40, ..SCREEN };
        assert_eq!(place_at((1500, 20), size, below, 6), (1500, 46));
        // More accounts than the screen has room for.
        assert_eq!(place_at((1500, 1000), (296, 1028), SCREEN, 6), (1500, 6));
    }

    #[test]
    fn never_leaves_the_screen() {
        // No room below: above the button.
        assert_eq!(
            place(button(300, 1000), MENU, WINDOW, SCREEN, false, 6).1,
            734
        );
        // A second screen on the left, a window narrower than the menu, and one
        // that is partly off the screen.
        let left = Area {
            x: -1280,
            y: 0,
            w: 1280,
            h: 984,
        };
        for window in [
            Area {
                x: -1280,
                y: 0,
                w: 200,
                h: 400,
            },
            Area {
                x: -1500,
                y: -40,
                w: 500,
                h: 400,
            },
        ] {
            for beside in [false, true] {
                let (x, y) = place(button(window.x + 8, 6), MENU, window, left, beside, 6);
                assert!((-1280..=-312).contains(&x), "x {x}");
                assert!((0..=984 - 260).contains(&y), "y {y}");
            }
        }
    }
}
