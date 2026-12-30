use crate::i18n::trf;
use serde::{Deserialize, Serialize};

/// A text the person saved to put in a message by typing "/" (quick-replies.js).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuickReply {
    pub title: String,
    pub text: String,
}

/// The settings page keeps to the same limits (main.js), so nothing it saves is cut.
const QUICK_REPLIES_MAX: usize = 100;
const QUICK_REPLY_TITLE_MAX: usize = 60;
const QUICK_REPLY_TEXT_MAX: usize = 4000;

/// Cut to at most `max` characters, ending on the last word boundary, so a name
/// taken from the text does not stop mid-word. Text with no space is cut as is.
fn cut_at_word(s: &str, max: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max {
        return s.to_string();
    }
    let hard: String = s.chars().take(max).collect();
    if s.chars().nth(max).is_some_and(char::is_whitespace) {
        return hard.trim_end().to_string();
    }
    match hard.rfind(char::is_whitespace) {
        Some(at) if at > 0 => hard[..at].trim_end().to_string(),
        _ => hard,
    }
}

/// Drop empty texts and name a reply without a title after its first line.
fn sanitize_quick_replies(list: Vec<QuickReply>) -> Vec<QuickReply> {
    let cut = |s: &str, max: usize| s.trim().chars().take(max).collect::<String>();
    list.into_iter()
        .filter_map(|r| {
            let text = cut(&r.text.replace("\r\n", "\n"), QUICK_REPLY_TEXT_MAX);
            let named = [r.title.as_str(), text.as_str()]
                .into_iter()
                .find(|s| !s.trim().is_empty())?;
            let title = cut_at_word(named.trim().lines().next()?, QUICK_REPLY_TITLE_MAX);
            (!text.is_empty()).then_some(QuickReply { title, text })
        })
        .take(QUICK_REPLIES_MAX)
        .collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub close_to_tray: bool,
    pub start_minimized: bool,
    pub autostart: bool,
    pub hotkey_enabled: bool,
    pub hotkey: String,
    /// Global shortcut that toggles the privacy blur in every account window.
    /// Off by default: a new global shortcut must not grab a key combination
    /// (Ctrl+Shift+B is the browsers' bookmarks bar) from users who never asked.
    pub blur_hotkey_enabled: bool,
    pub blur_hotkey: String,
    pub notifications: bool,
    /// Play WhatsApp's own message alert tones and give the native toasts a
    /// sound. Off silences both; calls still ring. On by default.
    pub notification_sound: bool,
    /// Windows: a sound file (WAV, MP3, M4A, WMA…) played instead of Windows'
    /// own toast sound. `None` keeps Windows' sound. Toasts of an unpackaged
    /// app cannot point at a file, so the toast goes silent and Zeph plays
    /// the file itself (see `sound`). A file that has gone away falls back to
    /// Windows' sound.
    pub notification_sound_file: Option<String>,
    pub notify_when_focused: bool,
    pub notify_active_chat: bool,
    /// Opt-in: while the app is locked, still deliver a generic private alert
    /// without sender name, avatar, or message preview. Off by default.
    pub notify_when_locked: bool,
    pub respect_muted: bool,
    /// Opt-in: suppress auto-played WhatsApp Web notification chimes.
    pub suppress_web_notification_sounds: bool,
    /// macOS only: the app lives in the menu bar, no Dock icon and no
    /// standard window. Every account stays connected in the background and
    /// opens as a panel from the tray. Off by default. Ignored on other platforms.
    pub menubar_only: bool,
    /// Linux/macOS: host every account in one window with a switcher instead
    /// of one window per account. Off by default; applies after a restart.
    /// Windows always uses a single window. Menu-bar-only mode wins if both
    /// are on.
    pub single_window: bool,
    /// macOS only: hide the Dock icon but keep the normal main window. The
    /// menu bar icon is forced on, since it becomes the way back to the app.
    pub hide_dock_icon: bool,
    /// Display zoom for the WhatsApp webview, 1.0 = the site's own sizing.
    pub zoom: f64,
    /// macOS only (issue #44): show the icon in the menu bar. With it off, the
    /// Dock icon brings a hidden window back. Windows and Linux always show the
    /// tray icon, since there it is the only way back to a hidden window.
    pub menu_bar_icon: bool,
    /// Interface language: `en`, `pt-BR`, `es`, `ar` or `id`. Defaults to the OS language
    /// (Portuguese, Spanish, Arabic or Indonesian for such a system, English otherwise).
    pub language: String,
    /// Folder downloads are saved to (issue #40). `None` keeps the OS Downloads
    /// folder. Checked when saved and again before each download; a folder that
    /// has gone away or is no longer writable falls back to Downloads.
    pub download_dir: Option<String>,
    /// Automatically extract multi-file WhatsApp batch downloads (.zip) into
    /// a chosen folder instead of saving the archive.
    pub extract_batch_zips: bool,
    /// Use the PNG copied into the config dir as the app icon (issue #54).
    pub custom_icon: bool,
    /// Network proxy for the WhatsApp webviews: `off`, `socks5` or `http`
    /// (issue #52). Applied when a webview is created, so changes need a restart.
    pub proxy_mode: String,
    pub proxy_host: String,
    pub proxy_port: u32,
    /// Look for a newer release on GitHub shortly after start and every six
    /// hours (github.com). On by default.
    pub auto_update_check: bool,
    /// Download and install a newer release without asking, where that needs no
    /// password (AppImage, macOS app: replaced in place; Windows: downloaded and
    /// verified, installed on a click). On by default; never for .deb or Flatpak.
    pub auto_update_install: bool,
    /// Linux: window title bar. `auto` hides it on tiling window managers
    /// (Hyprland, Sway, i3, ...) where the compositor draws none and GTK's
    /// fallback buttons do nothing useful; `show` / `hide` force it.
    /// Ignored on macOS and Windows. See `decorations`.
    pub title_bar: String,
    /// Theme: `system` (default, follows WhatsApp and the OS), `light` or
    /// `dark`. Applies immediately. See `theme`.
    pub theme: String,
    /// Accent colour of the settings page: `breeze` (default), `ember`, `iris` or
    /// `moss`. Applies immediately.
    pub accent: String,
    /// Settings → Look: the dark theme's background, one of `BACKDROPS`: `zeph`
    /// (default, midnight blue), `abyss`, `graphite`, `pixel` (which also squares
    /// every corner) or `glass` (`settings-ui/glass.css`). Applies immediately, to WhatsApp's page too when
    /// its colours are Zeph's. See `settings-ui/accent.css`.
    pub backdrop: String,
    /// How see-through the `glass` background is, 20 to 100. Applies immediately.
    pub glass: u8,
    /// Settings → Look: `accent` draws Zeph's logo in the accent colour,
    /// `original` keeps the teal one. `custom_icon` wins over both.
    pub logo: String,
    /// Settings → Look: Zeph's animations, one of `MOTIONS`: `system` (default),
    /// `full`, `reduced` or `off`. Applies immediately. See `look`.
    pub motion: String,
    /// Settings → Look: `zeph` (default) gives WhatsApp's page Zeph's colours,
    /// `whatsapp` leaves its own and makes the account bar match them. Applies
    /// immediately. See `resources/look.js`.
    pub page_colors: String,
    /// Settings → Look: the name above the chat list, one of `WORDMARKS`:
    /// `whatsapp` (default), `zeph` or `custom`. Applies immediately.
    pub wordmark: String,
    /// The name shown for `custom`; empty shows WhatsApp's own.
    pub wordmark_text: String,
    /// Width of WhatsApp's chat list in CSS pixels, set by dragging its edge.
    /// 0 leaves it to WhatsApp.
    pub chat_list_width: u32,
    /// Linux: `auto` uses the GPU, except on GPUs too old for WebKit's GPU
    /// compositor; `software` always renders in software (issue #87). Read at
    /// startup, so a change applies after a restart. See `gpu`.
    pub rendering: String,
    /// Hide WhatsApp's "get the Windows/Mac app" prompts (issue #83). Read when
    /// an account page is created, so a change applies after a restart. On by
    /// default: both people in the issue asked for it.
    pub hide_app_banner: bool,
    /// Show Zeph's own controls (account switcher, settings gear) inside
    /// WhatsApp's header (issue #95). Off leaves the page's DOM and CSS alone.
    /// Read when an account page is created, so a change applies after a
    /// restart. On by default.
    pub page_overlays: bool,
    /// Chrome / account-switcher layout: `minimal` (controls in WhatsApp header),
    /// `top` (tab bar above the page), or `rail` (vertical avatar rail on the left).
    /// Applies immediately without restarting.
    pub nav_style: String,
    /// Show unread counts: on the tray icon, the dock/taskbar badge, the window
    /// title and in the app's own account lists (issue #100). Notifications are
    /// unaffected. On by default.
    pub show_unread_counts: bool,
    /// With more than one account, start on the profile picker instead of
    /// opening the startup account at once (issue #102). Single-window mode
    /// only; read at startup. Off by default, so an update does not change
    /// what opens first; turn it on in Settings.
    pub show_profile_picker: bool,
    /// Unload an account page that has not been opened for this many hours
    /// (0 = never). It reloads when switched to; asleep, it gets no messages.
    pub sleep_idle_hours: u32,
    /// Do Not Disturb: no Zeph notifications between `quiet_start` and
    /// `quiet_end` (local time, "HH:MM"; the window may cross midnight).
    pub quiet_hours: bool,
    pub quiet_start: String,
    pub quiet_end: String,
    pub quick_replies: Vec<QuickReply>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            start_minimized: false,
            autostart: false,
            hotkey_enabled: true,
            hotkey: "CmdOrCtrl+Shift+W".to_string(),
            blur_hotkey_enabled: false,
            blur_hotkey: "CmdOrCtrl+Shift+B".to_string(),
            notifications: true,
            notification_sound: true,
            notification_sound_file: None,
            notify_when_focused: true,
            notify_active_chat: true,
            notify_when_locked: false,
            respect_muted: true,
            suppress_web_notification_sounds: false,
            menubar_only: false,
            single_window: false,
            hide_dock_icon: false,
            zoom: 1.0,
            menu_bar_icon: true,
            language: crate::i18n::system_default().to_string(),
            download_dir: None,
            extract_batch_zips: true,
            custom_icon: false,
            proxy_mode: crate::proxy::MODE_OFF.to_string(),
            proxy_host: String::new(),
            proxy_port: 0,
            auto_update_check: true,
            auto_update_install: true,
            title_bar: crate::decorations::AUTO.to_string(),
            theme: crate::theme::SYSTEM.to_string(),
            accent: ACCENTS[0].to_string(),
            backdrop: BACKDROPS[0].to_string(),
            glass: 60,
            logo: crate::look::LOGO_ACCENT.to_string(),
            motion: MOTIONS[0].to_string(),
            page_colors: PAGE_COLORS[0].to_string(),
            wordmark: WORDMARKS[0].to_string(),
            wordmark_text: String::new(),
            chat_list_width: 0,
            rendering: RENDERING_AUTO.to_string(),
            hide_app_banner: true,
            page_overlays: true,
            // Empty until sanitized so legacy settings files carrying only
            // `page_overlays: false` migrate to `top` rather than `minimal`.
            nav_style: String::new(),
            show_unread_counts: true,
            show_profile_picker: false,
            sleep_idle_hours: 0,
            quiet_hours: false,
            quiet_start: "22:00".to_string(),
            quiet_end: "08:00".to_string(),
            quick_replies: Vec::new(),
        }
    }
}

/// Settings → Rendering values (Linux; see `gpu`).
pub const RENDERING_AUTO: &str = "auto";
pub const RENDERING_SOFTWARE: &str = "software";

/// Unknown rendering values fall back to `auto`.
pub fn sanitize_rendering(value: &str) -> String {
    match value {
        RENDERING_SOFTWARE => value.to_string(),
        _ => RENDERING_AUTO.to_string(),
    }
}

/// Settings → Look accent colours; the first one is the default. The colours
/// themselves are in `settings-ui/accent.css`; `resources/integration.js` has
/// the one WhatsApp pages use and `icons/accents` the logos.
pub const ACCENTS: [&str; 4] = ["breeze", "ember", "iris", "moss"];
/// Backgrounds of the dark theme, the default first (see `Settings::backdrop`).
pub const BACKDROPS: [&str; 5] = ["zeph", "abyss", "graphite", "pixel", "glass"];

/// Unknown accents fall back to the default.
pub fn sanitize_accent(value: &str) -> String {
    let known = ACCENTS.iter().find(|a| **a == value);
    known.unwrap_or(&ACCENTS[0]).to_string()
}

/// Whose colours and name WhatsApp's page shows; the first ones are the defaults.
pub const PAGE_COLORS: [&str; 2] = ["zeph", "whatsapp"];
pub const WORDMARKS: [&str; 3] = ["whatsapp", "zeph", "custom"];
/// Longest own name above the chat list, also the `maxlength` in `index.html`.
pub const WORDMARK_MAX: usize = 20;

/// Unknown values fall back to the first choice.
pub fn sanitize_choice(value: &str, choices: &[&str]) -> String {
    let known = choices.iter().find(|c| **c == value);
    known.unwrap_or(&choices[0]).to_string()
}

/// One short line without control characters.
pub fn sanitize_wordmark_text(value: &str) -> String {
    let clean: String = value.chars().filter(|c| !c.is_control()).collect();
    let cut: String = clean.trim().chars().take(WORDMARK_MAX).collect();
    cut.trim_end().to_string()
}

/// Settings → Look animation choices; the first one is the default. What each one
/// does is in `settings-ui/motion.css`.
pub const MOTIONS: [&str; 4] = ["system", "full", "reduced", "off"];

/// Unknown choices follow the system.
pub fn sanitize_motion(value: &str) -> String {
    let known = MOTIONS.iter().find(|m| **m == value);
    known.unwrap_or(&MOTIONS[0]).to_string()
}

/// Settings → Appearance navigation bar layout (`minimal` | `top` | `rail`).
pub const NAV_STYLE_MINIMAL: &str = "minimal";
pub const NAV_STYLE_TOP: &str = "top";
pub const NAV_STYLE_RAIL: &str = "rail";

/// Resolve `nav_style`, migrating legacy `page_overlays` when `nav_style` is
/// empty or unrecognized.
pub fn sanitize_nav_style(value: &str, page_overlays: bool) -> String {
    match value {
        NAV_STYLE_MINIMAL | NAV_STYLE_TOP | NAV_STYLE_RAIL => value.to_string(),
        _ if page_overlays => NAV_STYLE_MINIMAL.to_string(),
        _ => NAV_STYLE_TOP.to_string(),
    }
}

/// Do two accelerator strings name the same key combination? Compared after
/// parsing, so "CmdOrCtrl+Shift+B" and "Shift+CmdOrCtrl+B" match. Unparseable
/// strings never match (registration reports those separately).
#[cfg(desktop)]
pub fn same_shortcut(a: &str, b: &str) -> bool {
    use tauri_plugin_global_shortcut::Shortcut;
    match (a.trim().parse::<Shortcut>(), b.trim().parse::<Shortcut>()) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

/// Is `pressed` the privacy-blur shortcut (enabled, valid, and distinct from
/// the show/hide shortcut, which always wins a tie)?
#[cfg(desktop)]
pub fn is_blur_shortcut(s: &Settings, pressed: &tauri_plugin_global_shortcut::Shortcut) -> bool {
    s.blur_hotkey_enabled
        && !same_shortcut(&s.blur_hotkey, &s.hotkey)
        && s.blur_hotkey
            .trim()
            .parse::<tauri_plugin_global_shortcut::Shortcut>()
            .is_ok_and(|b| &b == pressed)
}

pub fn start_hidden(preference: bool, args: &[String]) -> bool {
    if args.iter().any(|a| a == "--show") {
        return false;
    }
    if cfg!(windows) {
        // A manual launch from Start or a desktop shortcut has no startup flag
        // and should always show the window. Apply the preference only to OS
        // startup. Accept --minimized for older Run entries, but still respect
        // the saved preference; new entries use the explicit flag below.
        preference
            && args
                .iter()
                .any(|a| a == "--autostart" || a == "--minimized")
    } else {
        preference || args.iter().any(|a| a == "--minimized")
    }
}

/// Zoom bounds. The settings UI only offers four presets inside this range; the
/// clamp exists so a hand-edited settings.json cannot leave the app at a zoom
/// level from which the settings window is unreadable.
pub const ZOOM_MIN: f64 = 0.5;
pub const ZOOM_MAX: f64 = 2.0;

/// Levels the zoom shortcuts step through (Ctrl +/-, Ctrl+wheel), all inside
/// `ZOOM_MIN..=ZOOM_MAX`. They include the four presets of the Display size
/// control, so shortcut and dropdown agree where they overlap.
pub const ZOOM_STEPS: [f64; 10] = [0.5, 0.67, 0.75, 0.85, 1.0, 1.15, 1.25, 1.5, 1.75, 2.0];

/// What a zoom shortcut asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomAction {
    In,
    Out,
    Reset,
}

impl ZoomAction {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "in" => Some(Self::In),
            "out" => Some(Self::Out),
            "reset" => Some(Self::Reset),
            _ => None,
        }
    }
}

/// The zoom after one shortcut step. Steps to the next level strictly beyond
/// the current value, so an off-grid value (hand-edited, or from an older
/// build) lands on a level instead of skipping one; at the ends it stays put.
pub fn step_zoom(current: f64, action: ZoomAction) -> f64 {
    let cur = sanitize_zoom(current);
    const EPS: f64 = 1e-6;
    match action {
        ZoomAction::Reset => 1.0,
        ZoomAction::In => ZOOM_STEPS
            .iter()
            .copied()
            .find(|z| *z > cur + EPS)
            .unwrap_or(ZOOM_MAX),
        ZoomAction::Out => ZOOM_STEPS
            .iter()
            .rev()
            .copied()
            .find(|z| *z < cur - EPS)
            .unwrap_or(ZOOM_MIN),
    }
}

/// Minutes after midnight for a "HH:MM" string, if valid.
pub fn parse_hhmm(v: &str) -> Option<u32> {
    let (h, m) = v.trim().split_once(':')?;
    let (h, m) = (h.parse::<u32>().ok()?, m.parse::<u32>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Is `now` (minutes after midnight) inside the quiet window? A window whose
/// end is before its start crosses midnight; start == end means never.
pub fn in_quiet_window(start: u32, end: u32, now: u32) -> bool {
    if start <= end {
        (start..end).contains(&now)
    } else {
        now >= start || now < end
    }
}

/// True while Do Not Disturb is on and the local time is inside its window.
pub fn quiet_now(s: &Settings) -> bool {
    use chrono::Timelike;
    let (Some(start), Some(end)) = (parse_hhmm(&s.quiet_start), parse_hhmm(&s.quiet_end)) else {
        return false;
    };
    let now = chrono::Local::now();
    s.quiet_hours && in_quiet_window(start, end, now.hour() * 60 + now.minute())
}

/// Bring a zoom factor into range. A non-finite value (a `null` or a string in
/// the JSON deserialises to the default, but arithmetic in an older build could
/// still have written a NaN) falls back to 1.0 rather than to a bound.
pub fn sanitize_zoom(zoom: f64) -> f64 {
    if zoom.is_finite() {
        zoom.clamp(ZOOM_MIN, ZOOM_MAX)
    } else {
        1.0
    }
}

impl Settings {
    /// Repair values an older or hand-edited settings.json can carry.
    pub fn sanitized(mut self) -> Self {
        self.zoom = sanitize_zoom(self.zoom);
        self.language = crate::i18n::sanitize_code(&self.language);
        self.download_dir = self.download_dir.filter(|d| !d.trim().is_empty());
        self.notification_sound_file = self
            .notification_sound_file
            .filter(|f| !f.trim().is_empty());
        self.title_bar = crate::decorations::sanitize(&self.title_bar);
        self.theme = crate::theme::sanitize(&self.theme);
        self.accent = sanitize_accent(&self.accent);
        self.backdrop = sanitize_choice(&self.backdrop, &BACKDROPS);
        self.glass = self.glass.clamp(20, 100);
        self.logo = crate::look::sanitize_logo(&self.logo);
        self.motion = sanitize_motion(&self.motion);
        self.page_colors = sanitize_choice(&self.page_colors, &PAGE_COLORS);
        self.wordmark = sanitize_choice(&self.wordmark, &WORDMARKS);
        self.wordmark_text = sanitize_wordmark_text(&self.wordmark_text);
        if self.chat_list_width != 0 {
            self.chat_list_width = self.chat_list_width.clamp(265, 4000);
        }
        self.rendering = sanitize_rendering(&self.rendering);
        self.nav_style = sanitize_nav_style(&self.nav_style, self.page_overlays);
        self.page_overlays = self.nav_style == NAV_STYLE_MINIMAL;
        self.sleep_idle_hours = self.sleep_idle_hours.min(24 * 7);
        self.quick_replies = sanitize_quick_replies(self.quick_replies);
        if parse_hhmm(&self.quiet_start).is_none() {
            self.quiet_start = "22:00".into();
        }
        if parse_hhmm(&self.quiet_end).is_none() {
            self.quiet_end = "08:00".into();
        }
        // Menu-bar-only mode needs WKWebView's inactive-scheduling policy
        // (macOS 14+). Dropping the flag here means a settings file or an
        // older build can never leave the app in a mode it cannot sustain.
        #[cfg(target_os = "macos")]
        if !crate::menubar::supported() {
            self.menubar_only = false;
        }
        self
    }
}

use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[cfg(target_os = "linux")]
fn is_valid_flatpak_id(id: &str) -> bool {
    id.len() <= 255
        && id.split('.').count() >= 3
        && id.split('.').all(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
                && chars.all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

#[cfg(target_os = "linux")]
pub(crate) fn flatpak_id() -> Option<String> {
    std::env::var("FLATPAK_ID")
        .ok()
        .filter(|id| is_valid_flatpak_id(id))
}

#[cfg(target_os = "linux")]
fn flatpak_autostart_entry(flatpak_id: &str) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Zeph\n\
         Comment=Start Zeph minimized\n\
         Exec=flatpak run --command=zeph {flatpak_id} --minimized\n\
         Icon={flatpak_id}\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n\
         X-Flatpak={flatpak_id}\n"
    )
}

#[cfg(target_os = "linux")]
fn apply_flatpak_autostart(flatpak_id: &str, enabled: bool) -> std::io::Result<()> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "HOME is not set"))?;
    let dir = home.join(".config/autostart");
    let path = dir.join(format!("{flatpak_id}.desktop"));
    if enabled {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(path, flatpak_autostart_entry(flatpak_id))
    } else if path.exists() {
        std::fs::remove_file(path)
    } else {
        Ok(())
    }
}

fn settings_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = app.path().app_config_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("settings.json"))
}

pub fn load(app: &AppHandle) -> Settings {
    use crate::jsonfile::Loaded;
    let Ok(path) = settings_path(app) else {
        return Settings::default();
    };
    match crate::jsonfile::read::<Settings>(&path) {
        Loaded::Ok(s) | Loaded::Recovered(s) => s.sanitized(),
        Loaded::Missing => Settings::default(),
        Loaded::Corrupt => {
            crate::jsonfile::preserve_corrupt(&path);
            Settings::default()
        }
    }
}

pub fn save(app: &AppHandle, s: &Settings) -> tauri::Result<()> {
    let path = settings_path(app)?;
    crate::jsonfile::save(&path, s)?;
    Ok(())
}

/// Redraw every place that shows an unread count after the setting flipped.
fn refresh_unread_display(app: &AppHandle) {
    crate::tray::refresh_badge(app);
    crate::tray::rebuild_menu(app);
    let ui = app.clone();
    let _ = app.run_on_main_thread(move || crate::sessions::refresh_titles(&ui));
    crate::integration::broadcast(app);
}

/// Apply side effects of settings (autostart + global shortcut + the macOS menu bar).
/// Returns any non-fatal side-effect failures as one warning string;
/// persisted settings and zoom changes are still applied.
pub fn apply(app: &AppHandle, s: &Settings) -> Option<String> {
    // Zoom is a webview property, so it applies on every platform and takes
    // effect on the open account windows without a reload.
    let lang = crate::i18n::Lang::from_code(&s.language);
    if lang != crate::i18n::current() {
        crate::i18n::set(lang);
        crate::i18n::refresh(app);
    }
    crate::window::apply_zoom_all(app, s.zoom);
    if crate::unread::set_show(s.show_unread_counts) {
        refresh_unread_display(app);
    }
    crate::window::apply_notification_sound(app, s.notification_sound);
    crate::appicon::apply(app, s, false);
    crate::look::apply(app, s);
    crate::decorations::apply_all(app, &s.title_bar);
    crate::theme::apply(app, &s.theme);
    crate::sessions::apply_nav_style(app, &sanitize_nav_style(&s.nav_style, s.page_overlays));
    crate::integration::broadcast(app);

    // Menu-bar mode is only available where a hidden WKWebView keeps running
    // (macOS 14+); elsewhere the setting is ignored rather than dropping every
    // account's session the moment it is enabled.
    #[cfg(target_os = "macos")]
    // Single-window mode keeps its window set for the whole run, so a live
    // menu-bar toggle only takes effect after a restart (menu-bar wins then).
    let menubar_only = s.menubar_only && crate::menubar::supported() && !crate::sessions::enabled();
    #[cfg(target_os = "macos")]
    let hide_dock = menubar_only || s.hide_dock_icon;

    // In menu-bar-only mode the tray icon is the app's only entry point, so
    // it can never be hidden.
    #[cfg(target_os = "macos")]
    crate::tray::apply_visibility(app, s.menu_bar_icon || hide_dock);
    #[cfg(not(target_os = "macos"))]
    crate::tray::apply_visibility(app, s.menu_bar_icon);

    // macOS menu-bar mode: reconcile the live window set with the settings.
    #[cfg(target_os = "macos")]
    {
        if menubar_only {
            crate::menubar::enter_only(app);
        } else if crate::menubar::leave_only(app) {
            // Leaving menu-bar-only mode: reopen missing windows and show the
            // active one, so the app is never left with no visible window.
            for a in crate::accounts::load(app).accounts {
                let label = crate::accounts::window_label(&a.id);
                if app.get_webview_window(&label).is_none() {
                    let _ = crate::window::open_account_window(app, &a, true);
                }
            }
            crate::window::show_active(app);
        }

        // Menu-bar-only apps have no Dock presence.
        let policy = if hide_dock {
            tauri::ActivationPolicy::Accessory
        } else {
            tauri::ActivationPolicy::Regular
        };
        let h = app.clone();
        let _ = app.run_on_main_thread(move || {
            let _ = h.set_activation_policy(policy);
        });

        // Hold the App Nap shield only while menu-bar-only mode is on.
        crate::menubar::set_keep_alive(menubar_only);
    }

    #[cfg(desktop)]
    {
        let mut warnings = Vec::new();

        #[cfg(target_os = "linux")]
        let flatpak_autostart_handled = flatpak_id()
            .map(|id| {
                if let Err(e) = apply_flatpak_autostart(&id, s.autostart) {
                    warnings.push(trf(
                        "Não foi possível atualizar a inicialização automática: {0}",
                        &[&e],
                    ));
                }
                true
            })
            .unwrap_or(false);
        #[cfg(not(target_os = "linux"))]
        let flatpak_autostart_handled = false;

        if !flatpak_autostart_handled {
            use tauri_plugin_autostart::ManagerExt;
            let autostart = app.autolaunch();
            let result = if s.autostart {
                autostart.enable()
            } else {
                // Windows reports NotFound when removing a Run entry that isn't
                // there, so turning off what is already off would warn.
                autostart
                    .is_enabled()
                    .and_then(|on| if on { autostart.disable() } else { Ok(()) })
            };
            if let Err(e) = result {
                warnings.push(trf(
                    "Não foi possível atualizar a inicialização automática: {0}",
                    &[&e],
                ));
            }
        }

        use tauri_plugin_global_shortcut::GlobalShortcutExt;
        let gs = app.global_shortcut();
        let _ = gs.unregister_all();
        if s.hotkey_enabled && !s.hotkey.trim().is_empty() {
            if let Err(e) = gs.register(s.hotkey.as_str()) {
                warnings.push(trf(
                    "Não foi possível registrar o atalho (ele pode estar em uso): {0}",
                    &[&e],
                ));
            }
        }
        if s.blur_hotkey_enabled && !s.blur_hotkey.trim().is_empty() {
            if same_shortcut(&s.blur_hotkey, &s.hotkey) {
                warnings.push(trf(
                    "O atalho para desfocar não pode ser igual ao atalho de mostrar/ocultar: {0}",
                    &[&s.blur_hotkey],
                ));
            } else if let Err(e) = gs.register(s.blur_hotkey.as_str()) {
                warnings.push(trf(
                    "Não foi possível registrar o atalho (ele pode estar em uso): {0}",
                    &[&e],
                ));
            }
        }
        if warnings.is_empty() {
            None
        } else {
            Some(warnings.join("; "))
        }
    }
    #[cfg(not(desktop))]
    {
        let _ = (app, s);
        None
    }
}

#[cfg(test)]
mod tests {
    use super::{sanitize_zoom, step_zoom, Settings, ZoomAction, ZOOM_MAX, ZOOM_MIN, ZOOM_STEPS};

    #[cfg(target_os = "linux")]
    use super::{flatpak_autostart_entry, is_valid_flatpak_id};

    #[test]
    fn quick_replies_are_trimmed_named_and_limited() {
        let s: Settings = serde_json::from_str(
            r#"{"quick_replies":[{"title":" Hi ","text":" Hello\r\nthere "},{"title":"x","text":"  "},{"text":"First line\nsecond"}]}"#,
        )
        .unwrap();
        let mut list = s.sanitized().quick_replies;
        let pairs: Vec<_> = list
            .iter()
            .map(|r| (r.title.as_str(), r.text.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [("Hi", "Hello\nthere"), ("First line", "First line\nsecond")]
        );
        list = vec![list[0].clone(); 150];
        list[0].text = "é".repeat(5000);
        let s = Settings {
            quick_replies: list,
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(s.quick_replies.len(), 100);
        assert_eq!(s.quick_replies[0].text.chars().count(), 4000);
    }

    #[test]
    fn a_long_unnamed_quick_reply_is_named_at_a_word_boundary() {
        let long = "word ".repeat(20);
        let s: Settings =
            serde_json::from_str(&format!(r#"{{"quick_replies":[{{"text":"{long}"}}]}}"#)).unwrap();
        let title = s.sanitized().quick_replies[0].title.clone();
        assert!(title.chars().count() <= 60, "{title}");
        assert!(long.starts_with(title.as_str()), "{title}");
        assert!(title.ends_with("word"), "{title}");

        // Exact word boundary at max keeps the final complete word intact.
        let exact = format!("{}exact tail", "word ".repeat(11));
        let s: Settings =
            serde_json::from_str(&format!(r#"{{"quick_replies":[{{"text":"{exact}"}}]}}"#))
                .unwrap();
        let title = s.sanitized().quick_replies[0].title.clone();
        assert_eq!(title.chars().count(), 60);
        assert!(title.ends_with("exact"), "{title}");

        // No space to cut at: the plain character limit still applies.
        let s: Settings = serde_json::from_str(&format!(
            r#"{{"quick_replies":[{{"text":"{}"}}]}}"#,
            "é".repeat(80)
        ))
        .unwrap();
        assert_eq!(s.sanitized().quick_replies[0].title.chars().count(), 60);
    }

    #[test]
    fn old_settings_keep_default_download_folder_and_icon() {
        let s: Settings = serde_json::from_str(r#"{"notifications":false}"#).unwrap();
        assert_eq!(s.download_dir, None);
        assert!(!s.custom_icon);
        let blank = Settings {
            download_dir: Some("  ".into()),
            ..Settings::default()
        };
        assert_eq!(blank.sanitized().download_dir, None);
    }

    #[test]
    fn unread_counts_default_on_picker_default_off_and_round_trip() {
        let s: Settings = serde_json::from_str(r#"{"notifications":false}"#).unwrap();
        assert!(s.show_unread_counts && !s.show_profile_picker);
        let off: Settings =
            serde_json::from_str(r#"{"show_unread_counts":false,"show_profile_picker":false}"#)
                .unwrap();
        let off = off.sanitized();
        assert!(!off.show_unread_counts);
        assert!(!off.show_profile_picker);
    }

    #[test]
    fn page_overlays_default_on_and_round_trips() {
        let s: Settings = serde_json::from_str(r#"{"notifications":false}"#).unwrap();
        assert!(s.page_overlays);
        let off: Settings = serde_json::from_str(r#"{"page_overlays":false}"#).unwrap();
        assert!(!off.page_overlays);
        assert!(!off.sanitized().page_overlays);
    }

    #[test]
    fn extract_batch_zips_defaults_on_and_round_trips() {
        let s: Settings = serde_json::from_str(r#"{"notifications":false}"#).unwrap();
        assert!(s.extract_batch_zips);
        let off: Settings = serde_json::from_str(r#"{"extract_batch_zips":false}"#).unwrap();
        assert!(!off.extract_batch_zips);
        assert!(!off.sanitized().extract_batch_zips);
    }

    #[test]
    fn old_settings_enable_new_notification_preferences() {
        let s: Settings = serde_json::from_str(r#"{"notifications":false}"#).unwrap();
        assert!(!s.notifications);
        assert!(s.notification_sound);
        assert!(s.notify_when_focused && s.notify_active_chat && s.respect_muted);
        assert!(!s.suppress_web_notification_sounds);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn flatpak_id_validation_blocks_path_and_desktop_entry_injection() {
        assert!(is_valid_flatpak_id("io.github.unnamedpeoplechin.zeph"));
        assert!(!is_valid_flatpak_id("../../autostart"));
        assert!(!is_valid_flatpak_id(
            "io.github.unnamedpeoplechin.zeph\nExec=sh"
        ));
        assert!(!is_valid_flatpak_id("io..Zeph"));
        assert!(!is_valid_flatpak_id("io.github.505Zeph"));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn flatpak_autostart_entry_reenters_the_sandbox() {
        let entry = flatpak_autostart_entry("io.github.unnamedpeoplechin.zeph");
        assert!(entry.contains(
            "Exec=flatpak run --command=zeph io.github.unnamedpeoplechin.zeph --minimized"
        ));
        assert!(entry.contains("Icon=io.github.unnamedpeoplechin.zeph"));
        assert!(entry.contains("X-Flatpak=io.github.unnamedpeoplechin.zeph"));
        assert!(!entry.contains("Exec=/app/bin/zeph"));
    }

    #[test]
    fn defaults_are_sane() {
        let s = Settings::default();
        assert!(s.close_to_tray);
        assert!(s.notifications);
        assert!(s.notification_sound);
        // The menu-bar mode is opt-in.
        assert!(!s.menubar_only);
        assert_eq!(s.hotkey, "CmdOrCtrl+Shift+W");
        assert!(!s.autostart);
        assert_eq!(s.zoom, 1.0);
        assert!(s.menu_bar_icon);
    }

    #[test]
    fn zoom_steps_are_in_range_and_ascending() {
        assert!(ZOOM_STEPS.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(ZOOM_STEPS[0], ZOOM_MIN);
        assert_eq!(ZOOM_STEPS[ZOOM_STEPS.len() - 1], ZOOM_MAX);
        assert!(ZOOM_STEPS.contains(&1.0));
    }

    #[test]
    fn zoom_in_and_out_walk_the_levels() {
        assert_eq!(step_zoom(1.0, ZoomAction::In), 1.15);
        assert_eq!(step_zoom(1.0, ZoomAction::Out), 0.85);
        assert_eq!(step_zoom(1.15, ZoomAction::Out), 1.0);
        assert_eq!(step_zoom(0.75, ZoomAction::In), 0.85);
        assert_eq!(step_zoom(1.5, ZoomAction::Reset), 1.0);
    }

    #[test]
    fn zoom_stops_at_the_ends() {
        assert_eq!(step_zoom(ZOOM_MAX, ZoomAction::In), ZOOM_MAX);
        assert_eq!(step_zoom(ZOOM_MIN, ZoomAction::Out), ZOOM_MIN);
    }

    #[test]
    fn off_grid_zoom_lands_on_the_next_level() {
        assert_eq!(step_zoom(1.05, ZoomAction::In), 1.15);
        assert_eq!(step_zoom(1.05, ZoomAction::Out), 1.0);
        assert_eq!(step_zoom(f64::NAN, ZoomAction::In), 1.15);
        assert_eq!(step_zoom(9.0, ZoomAction::Out), 1.75);
    }

    #[test]
    fn zoom_action_parses_only_known_names() {
        assert_eq!(ZoomAction::parse("in"), Some(ZoomAction::In));
        assert_eq!(ZoomAction::parse("sideways"), None);
    }

    #[test]
    fn zoom_presets_survive_sanitizing() {
        for z in [0.75, 0.85, 1.0, 1.15] {
            assert_eq!(sanitize_zoom(z), z);
        }
    }

    #[test]
    fn out_of_range_zoom_is_clamped() {
        assert_eq!(sanitize_zoom(0.01), ZOOM_MIN);
        assert_eq!(sanitize_zoom(9.0), ZOOM_MAX);
        assert_eq!(sanitize_zoom(-1.0), ZOOM_MIN);
    }

    #[test]
    fn non_finite_zoom_falls_back_to_unscaled() {
        assert_eq!(sanitize_zoom(f64::NAN), 1.0);
        assert_eq!(sanitize_zoom(f64::INFINITY), 1.0);
    }

    #[test]
    fn zoom_from_json_is_sanitized() {
        let s: Settings = serde_json::from_str(r#"{"zoom": 12}"#).unwrap();
        assert_eq!(s.sanitized().zoom, ZOOM_MAX);
        // Absent in a settings.json written by an older build.
        let s: Settings = serde_json::from_str(r#"{"autostart": true}"#).unwrap();
        assert_eq!(s.sanitized().zoom, 1.0);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let s: Settings = serde_json::from_str(r#"{"autostart": true}"#).unwrap();
        assert!(s.autostart);
        assert!(s.close_to_tray);
        assert_eq!(s.hotkey, "CmdOrCtrl+Shift+W");
        // Absent in a settings.json written before issue #44: keep the icon.
        assert!(s.menu_bar_icon);
    }

    #[test]
    fn empty_json_is_all_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn roundtrip() {
        let s = Settings {
            autostart: true,
            hotkey: "Ctrl+Alt+W".into(),
            ..Default::default()
        };
        let json = serde_json::to_string(&s).unwrap();
        let back: Settings = serde_json::from_str(&json).unwrap();
        assert_eq!(s, back);
    }
    #[test]
    fn explicit_foreground_launch_overrides_background_preference() {
        let args = |items: &[&str]| items.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(super::start_hidden(true, &args(&[])), !cfg!(windows));
        assert_eq!(
            super::start_hidden(false, &args(&["--minimized"])),
            !cfg!(windows)
        );
        assert!(!super::start_hidden(true, &args(&["--show"])));
        assert!(!super::start_hidden(
            true,
            &args(&["--show", "--minimized"])
        ));
        assert!(!super::start_hidden(false, &args(&[])));
    }

    #[cfg(windows)]
    #[test]
    fn start_minimized_only_affects_system_autostart() {
        assert!(!super::start_hidden(true, &[]));
        assert!(super::start_hidden(true, &["--autostart".into()]));
        assert!(!super::start_hidden(false, &["--autostart".into()]));
        assert!(!super::start_hidden(false, &["--minimized".into()]));
        assert!(!super::start_hidden(
            true,
            &["--autostart".into(), "--show".into()]
        ));
    }
}

#[cfg(all(test, desktop))]
mod blur_shortcut_tests {
    use super::{is_blur_shortcut, same_shortcut, Settings};
    use tauri_plugin_global_shortcut::Shortcut;

    #[test]
    fn blur_shortcut_is_off_by_default() {
        let s = Settings::default();
        assert!(!s.blur_hotkey_enabled);
        let b: Shortcut = s.blur_hotkey.parse().unwrap();
        assert!(!is_blur_shortcut(&s, &b));
    }

    #[test]
    fn enabled_blur_shortcut_matches_only_itself() {
        let s = Settings {
            blur_hotkey_enabled: true,
            ..Settings::default()
        };
        let blur: Shortcut = "CmdOrCtrl+Shift+B".parse().unwrap();
        let toggle: Shortcut = s.hotkey.parse().unwrap();
        assert!(is_blur_shortcut(&s, &blur));
        assert!(!is_blur_shortcut(&s, &toggle));
    }

    #[test]
    fn show_hide_shortcut_wins_a_tie() {
        let s = Settings {
            blur_hotkey_enabled: true,
            blur_hotkey: "Shift+CmdOrCtrl+W".into(),
            ..Settings::default()
        };
        assert!(same_shortcut(&s.blur_hotkey, &s.hotkey));
        let pressed: Shortcut = s.hotkey.parse().unwrap();
        assert!(!is_blur_shortcut(&s, &pressed));
    }

    #[test]
    fn unparseable_shortcuts_never_match() {
        assert!(!same_shortcut("not a key", "not a key"));
    }

    #[test]
    fn quiet_hours_parse_and_window() {
        assert_eq!(crate::settings::parse_hhmm("22:00"), Some(1320));
        assert_eq!(crate::settings::parse_hhmm("7:05"), Some(425));
        assert_eq!(crate::settings::parse_hhmm("24:00"), None);
        assert_eq!(crate::settings::parse_hhmm("ab"), None);
        // Crosses midnight.
        assert!(crate::settings::in_quiet_window(1320, 480, 1380));
        assert!(crate::settings::in_quiet_window(1320, 480, 60));
        assert!(!crate::settings::in_quiet_window(1320, 480, 600));
        // Same day.
        assert!(crate::settings::in_quiet_window(780, 840, 800));
        assert!(!crate::settings::in_quiet_window(780, 840, 840));
        // Empty window.
        assert!(!crate::settings::in_quiet_window(600, 600, 600));
    }

    #[test]
    fn bad_quiet_times_fall_back() {
        let s = Settings {
            quiet_start: "99:99".into(),
            quiet_end: "".into(),
            ..Settings::default()
        }
        .sanitized();
        assert_eq!(
            (s.quiet_start.as_str(), s.quiet_end.as_str()),
            ("22:00", "08:00")
        );
    }

    #[test]
    fn accent_defaults_and_rejects_unknown_values() {
        let accent = |json: &str| {
            serde_json::from_str::<Settings>(json)
                .unwrap()
                .sanitized()
                .accent
        };
        assert_eq!(accent("{}"), "breeze");
        assert_eq!(accent(r#"{"accent":"moss"}"#), "moss");
        assert_eq!(accent(r#"{"accent":"red;}"}"#), "breeze");
    }

    #[test]
    fn page_look_defaults_and_rejects_unknown_values() {
        let s = Settings::default();
        assert_eq!((&*s.page_colors, &*s.wordmark), ("zeph", "whatsapp"));
        let glass = |glass| {
            let s = Settings {
                glass,
                ..Settings::default()
            };
            s.sanitized().glass
        };
        assert_eq!((glass(0), glass(60), glass(255)), (20, 60, 100));
        let list = |chat_list_width| {
            let s = Settings {
                chat_list_width,
                ..Settings::default()
            };
            s.sanitized().chat_list_width
        };
        assert_eq!((list(0), list(12), list(420)), (0, 265, 420));
        use crate::settings::*;
        assert_eq!(sanitize_choice("whatsapp", &PAGE_COLORS), "whatsapp");
        assert_eq!(sanitize_choice("custom", &WORDMARKS), "custom");
        assert_eq!(sanitize_choice("\"});alert(1)//", &PAGE_COLORS), "zeph");
        assert_eq!(
            sanitize_wordmark_text("  Ruang\n Kerja\u{7}  "),
            "Ruang Kerja"
        );
        assert_eq!(sanitize_wordmark_text(&"é".repeat(50)).chars().count(), 20);
    }

    #[test]
    fn motion_follows_the_system_unless_a_known_choice_is_made() {
        use crate::settings::sanitize_motion;
        assert_eq!(Settings::default().motion, "system");
        assert_eq!(sanitize_motion("off"), "off");
        assert_eq!(sanitize_motion("reduced"), "reduced");
        assert_eq!(sanitize_motion("\"><script>"), "system");
    }

    #[test]
    fn nav_style_migrates_legacy_page_overlays_and_round_trips() {
        let empty = serde_json::from_str::<Settings>("{}").unwrap().sanitized();
        assert_eq!(empty.nav_style, "minimal");
        assert!(empty.page_overlays);

        let legacy_off = serde_json::from_str::<Settings>(r#"{"page_overlays":false}"#)
            .unwrap()
            .sanitized();
        assert_eq!(legacy_off.nav_style, "top");
        assert!(!legacy_off.page_overlays);

        let rail = serde_json::from_str::<Settings>(r#"{"nav_style":"rail"}"#)
            .unwrap()
            .sanitized();
        assert_eq!(rail.nav_style, "rail");
        assert!(!rail.page_overlays);

        let top = serde_json::from_str::<Settings>(r#"{"nav_style":"top"}"#)
            .unwrap()
            .sanitized();
        assert_eq!(top.nav_style, "top");
        assert!(!top.page_overlays);

        let minimal =
            serde_json::from_str::<Settings>(r#"{"nav_style":"minimal","page_overlays":false}"#)
                .unwrap()
                .sanitized();
        assert_eq!(minimal.nav_style, "minimal");
        assert!(minimal.page_overlays);

        let unknown =
            serde_json::from_str::<Settings>(r#"{"nav_style":"unknown","page_overlays":false}"#)
                .unwrap()
                .sanitized();
        assert_eq!(unknown.nav_style, "top");
        assert!(!unknown.page_overlays);
    }

    #[test]
    fn notify_when_locked_defaults_off_and_round_trips() {
        let empty = serde_json::from_str::<Settings>("{}").unwrap().sanitized();
        assert!(!empty.notify_when_locked);

        let on = serde_json::from_str::<Settings>(r#"{"notify_when_locked":true}"#)
            .unwrap()
            .sanitized();
        assert!(on.notify_when_locked);
    }
}
