//! Settings → Look: the accent colour and the animations of every Zeph page, and
//! Zeph's logo in that colour. Pages get the names in `data-accent` and
//! `data-motion` (see `settings-ui/accent.css` and `motion.css`); WhatsApp pages
//! get them through `integration`'s state. The user's own PNG is `appicon`'s business.

use crate::settings::{Settings, ACCENTS, MOTIONS};
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

pub const LOGO_ACCENT: &str = "accent";
pub const LOGO_ORIGINAL: &str = "original";

/// Unknown values mean the default: the logo follows the accent.
pub fn sanitize_logo(value: &str) -> String {
    match value {
        LOGO_ORIGINAL => LOGO_ORIGINAL,
        _ => LOGO_ACCENT,
    }
    .to_string()
}

/// The accent Zeph's logo is drawn in. With a custom PNG the places that still
/// show Zeph's logo (the tray, notifications) keep the original.
pub fn logo_accent(s: &Settings) -> &str {
    if s.custom_icon || s.logo == LOGO_ORIGINAL {
        ACCENTS[0]
    } else {
        &s.accent
    }
}

pub fn logo_png(s: &Settings) -> &'static [u8] {
    match logo_accent(s) {
        "ember" => include_bytes!("../icons/accents/ember.png"),
        "iris" => include_bytes!("../icons/accents/iris.png"),
        "moss" => include_bytes!("../icons/accents/moss.png"),
        _ => crate::appicon::DEFAULT_ICON,
    }
}

/// The logo drawn for 32 px and less, without an unread dot.
pub fn small_png(s: &Settings) -> &'static [u8] {
    match logo_accent(s) {
        "ember" => include_bytes!("../icons/accents/ember-tray.png"),
        "iris" => include_bytes!("../icons/accents/iris-tray.png"),
        "moss" => include_bytes!("../icons/accents/moss-tray.png"),
        _ => include_bytes!("../icons/tray.png"),
    }
}

/// The logo in a notification's header: the small artwork at 40 px, from which
/// Windows scales cleanly (it shows 16 px at 100 % scaling, 20 px at 125 %…).
#[cfg(windows)]
pub fn toast_png(s: &Settings) -> &'static [u8] {
    match logo_accent(s) {
        "ember" => include_bytes!("../icons/accents/ember-toast.png"),
        "iris" => include_bytes!("../icons/accents/iris-toast.png"),
        "moss" => include_bytes!("../icons/accents/moss-toast.png"),
        _ => include_bytes!("../icons/toast.png"),
    }
}

/// Windows and Linux; the macOS menu bar uses a template image (see `tray`).
#[cfg(not(target_os = "macos"))]
pub fn tray_png(s: &Settings, unread: bool) -> &'static [u8] {
    match (logo_accent(s), unread) {
        ("ember", true) => include_bytes!("../icons/accents/ember-unread.png"),
        ("iris", true) => include_bytes!("../icons/accents/iris-unread.png"),
        ("moss", true) => include_bytes!("../icons/accents/moss-unread.png"),
        (_, true) => include_bytes!("../icons/tray-unread.png"),
        (_, false) => small_png(s),
    }
}

/// Windows' energy/battery saver is on.
fn saving_power() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
        let mut status = SYSTEM_POWER_STATUS::default();
        // SAFETY: fills the struct it is given.
        unsafe { GetSystemPowerStatus(&mut status) }.is_ok() && status.SystemStatusFlag == 1
    }
    #[cfg(not(windows))]
    false
}

fn motion_for(choice: &str, saving_power: bool) -> &str {
    if choice == MOTIONS[0] && saving_power {
        "reduced"
    } else {
        choice
    }
}

/// The animations pages should run now. Pages themselves add the system's
/// reduced-motion setting to `system`.
pub fn motion(s: &Settings) -> &str {
    motion_for(&s.motion, saving_power())
}

/// Battery saver has no event we listen to; look again when a window gets focus.
pub fn on_focus(app: &AppHandle) {
    static LAST: AtomicBool = AtomicBool::new(false);
    let now = saving_power();
    if LAST.swap(now, Ordering::Relaxed) != now {
        apply(app, &crate::settings::load(app));
        crate::integration::broadcast(app);
    }
}

/// Sets `data-accent` and `data-motion` before a page first paints. The root
/// element may not exist yet when this runs, hence the second try.
pub fn init_script(app: &AppHandle) -> String {
    let s = crate::settings::load(app);
    let (accent, motion, page, backdrop) = (&s.accent, motion(&s), &s.page_colors, &s.backdrop);
    let glass = f32::from(s.glass) / 100.0;
    format!(
        "(function(){{function set(){{var r=document.documentElement;if(r){{r.dataset.accent={accent:?};r.dataset.motion={motion:?};r.dataset.page={page:?};r.dataset.backdrop={backdrop:?};r.style.setProperty(\"--glass\",{glass})}}}}set();document.addEventListener(\"DOMContentLoaded\",set,{{once:true}})}})();"
    )
}

/// What `resources/look.js` needs on a WhatsApp page.
fn page_look(s: &Settings) -> String {
    serde_json::json!({ "accent": s.accent, "backdrop": s.backdrop, "glass": f32::from(s.glass) / 100.0, "page_colors": s.page_colors, "wordmark": s.wordmark, "wordmark_text": s.wordmark_text, "chat_list": s.chat_list_width })
        .to_string()
}

pub fn page_script(app: &AppHandle) -> String {
    format!(
        "window.__zephLookFirst={};{}{}",
        page_look(&crate::settings::load(app)),
        include_str!("../resources/look.js"),
        include_str!("../resources/chat-list.js")
    )
}

/// Put the look on Zeph's open pages and on WhatsApp's.
pub fn apply(app: &AppHandle, s: &Settings) {
    let (accent, motion, page, backdrop) = (&s.accent, motion(s), &s.page_colors, &s.backdrop);
    let glass = f32::from(s.glass) / 100.0;
    for (label, view) in app.webviews() {
        if label.starts_with("wa-") {
            let look = page_look(s);
            let _ = view.eval(format!("window.__zephLook&&window.__zephLook({look})"));
        } else if view.url().is_ok_and(|u| crate::integration::local_url(&u)) {
            let _ = view.eval(format!(
                "Object.assign(document.documentElement.dataset,{{accent:{accent:?},motion:{motion:?},page:{page:?},backdrop:{backdrop:?}}});document.documentElement.style.setProperty('--glass',{glass})"
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(accent: &str, logo: &str, custom_icon: bool) -> Settings {
        Settings {
            accent: accent.into(),
            logo: logo.into(),
            custom_icon,
            ..Settings::default()
        }
    }

    #[test]
    fn battery_saver_only_reduces_animations_that_follow_the_system() {
        assert_eq!(motion_for("system", true), "reduced");
        assert_eq!(motion_for("system", false), "system");
        assert_eq!(motion_for("full", true), "full");
        assert_eq!(motion_for("off", true), "off");
    }

    #[test]
    fn unknown_logos_follow_the_accent() {
        assert_eq!(sanitize_logo("original"), LOGO_ORIGINAL);
        assert_eq!(sanitize_logo("accent"), LOGO_ACCENT);
        assert_eq!(sanitize_logo("whatsapp"), LOGO_ACCENT);
        assert_eq!(Settings::default().logo, LOGO_ACCENT);
    }

    #[test]
    fn the_logo_follows_the_accent_unless_told_otherwise() {
        assert_eq!(logo_accent(&settings("iris", "accent", false)), "iris");
        assert_eq!(logo_accent(&settings("iris", "original", false)), "breeze");
        assert_eq!(logo_accent(&settings("iris", "accent", true)), "breeze");
    }

    #[test]
    fn every_accent_has_its_own_valid_logo() {
        let mut seen: Vec<&[u8]> = Vec::new();
        for accent in ACCENTS {
            let png = logo_png(&settings(accent, "accent", false));
            assert_eq!(crate::appicon::validate(png), Ok(()), "{accent}");
            assert!(!seen.contains(&png), "{accent} has no logo of its own");
            seen.push(png);
        }
    }

    #[cfg(not(target_os = "macos"))]
    #[test]
    fn every_accent_has_its_own_unread_tray_icon() {
        let mut seen: Vec<&[u8]> = Vec::new();
        for accent in ACCENTS {
            let s = settings(accent, "accent", false);
            let png = tray_png(&s, true);
            assert_eq!(crate::appicon::validate(png), Ok(()), "{accent}");
            assert_ne!(png, tray_png(&s, false), "{accent}");
            assert!(!seen.contains(&png), "{accent} shares another's icon");
            seen.push(png);
        }
    }
}
