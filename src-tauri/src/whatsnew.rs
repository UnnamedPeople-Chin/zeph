//! "What's new" after an update: this version's section of CHANGELOG.md,
//! built into the app (no network), shown once over WhatsApp, in the account on
//! screen. It waits until the window is visible and the app lock is open, so a
//! locked or tray-only start never pops it up. With Zeph's elements on WhatsApp's
//! page turned off (Settings -> Look) it opens in Settings instead.
//!
//! `whats-new.json` in the config folder remembers the last version shown. A
//! fresh install has nothing to announce and only records its version; an
//! existing install without the file (anything before 1.1.0) is an upgrade.

use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Manager};

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
static PENDING: AtomicBool = AtomicBool::new(false);
/// Defines `__zephWhatsNew(info)` on WhatsApp's page, once per page.
const PAGE_JS: &str = concat!(
    "(function(ReleaseNotes){",
    include_str!("../resources/whatsnew.js"),
    "})((function(){var window={};",
    include_str!("../../settings-ui/notes.js"),
    "return window.ReleaseNotes;})());"
);

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Seen {
    version: String,
}

/// The body of `## <version>` up to the next `## ` heading, trimmed.
pub fn section(changelog: &str, version: &str) -> Option<String> {
    let mut lines = changelog.lines();
    lines.find(|l| {
        l.strip_prefix("## ")
            .is_some_and(|h| h == version || h.starts_with(&format!("{version} ")))
    })?;
    let body: Vec<&str> = lines.take_while(|l| !l.starts_with("## ")).collect();
    let body = body.join("\n").trim().to_string();
    (!body.is_empty()).then_some(body)
}

/// Whether to announce `current`, given the last version shown and whether
/// Zeph had been set up before this start.
pub fn should_show(seen: Option<&str>, current: &str, existed_before: bool) -> bool {
    match seen {
        Some(v) => v != current,
        None => existed_before,
    }
}

fn path(app: &AppHandle) -> Option<std::path::PathBuf> {
    Some(app.path().app_config_dir().ok()?.join("whats-new.json"))
}

fn remember(app: &AppHandle) {
    if let Some(p) = path(app) {
        let seen = Seen {
            version: app.package_info().version.to_string(),
        };
        if let Err(e) = crate::jsonfile::save(&p, &seen) {
            crate::dlog::log(&format!("whats-new: save failed: {e}"));
        }
    }
}

/// Decide at startup, before the account file is created on a first run.
pub fn init(app: &AppHandle) {
    let current = app.package_info().version.to_string();
    let Some(p) = path(app) else { return };
    let seen = match crate::jsonfile::read::<Seen>(&p) {
        crate::jsonfile::Loaded::Ok(s) => Some(s.version),
        _ => None,
    };
    let existed = p.with_file_name("accounts.json").is_file();
    let smoke = cfg!(debug_assertions) && std::env::var("ZEPH_SMOKE").as_deref() == Ok("1");
    if smoke || section(CHANGELOG, &current).is_none() {
        return;
    }
    if !should_show(seen.as_deref(), &current, existed) {
        if seen.is_none() {
            remember(app);
        }
        return;
    }
    announce(app);
}

/// Show the notes as soon as an account is on screen, until they are read.
pub fn announce(app: &AppHandle) {
    PENDING.store(true, Ordering::SeqCst);
    crate::dlog::log("whats-new: pending");
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if !PENDING.load(Ordering::SeqCst) {
            return;
        }
        if !crate::lock::is_unlocked(&app) {
            continue;
        }
        let Some(view) = crate::sessions::on_screen(&app) else {
            continue;
        };
        if !crate::settings::load(&app).page_overlays {
            crate::window::open_settings_window(&app);
            return;
        }
        // Again every second: the page may still be loading, or load again.
        if let Some(script) = notes(&app).map(|info| script(&info)) {
            let _ = view.eval(script);
        }
    });
}

fn script(info: &serde_json::Value) -> String {
    format!("{PAGE_JS}window.__zephWhatsNew&&window.__zephWhatsNew({info});")
}

fn notes(app: &AppHandle) -> Option<serde_json::Value> {
    let version = app.package_info().version.to_string();
    Some(serde_json::json!({
        "version": version,
        "notes": section(CHANGELOG, &version)?,
        "title": crate::i18n::tr("Novidades desta versão"),
        "ok": crate::i18n::tr("Entendi"),
        "rtl": crate::i18n::current() == crate::i18n::Lang::Ar,
    }))
}

/// The notes for Settings, while they are pending and WhatsApp's page is off limits.
pub fn pending(app: &AppHandle) -> Option<serde_json::Value> {
    let here = PENDING.load(Ordering::SeqCst) && !crate::settings::load(app).page_overlays;
    here.then(|| notes(app)).flatten()
}

/// The person closed the notes: never show this version's again.
pub fn seen(app: &AppHandle) {
    if !PENDING.swap(false, Ordering::SeqCst) {
        return;
    }
    remember(app);
    // Also open in another account when the person switched before reading them.
    for (label, view) in app.webviews() {
        if crate::accounts::id_from_label(&label).is_some() {
            let _ = view.eval("window.__zephWhatsNew&&window.__zephWhatsNew(null)");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "# Changelog\n\nIntro.\n\n## 1.1.0 — 2026-12-22\n\n### Added\n\n- A\n\n## 1.0.1 — 2026-12-21\n\n- B\n";

    #[test]
    fn finds_the_section_of_a_version() {
        assert_eq!(section(LOG, "1.1.0").as_deref(), Some("### Added\n\n- A"));
        assert_eq!(section(LOG, "1.0.1").as_deref(), Some("- B"));
        assert_eq!(section(LOG, "1.0"), None);
        assert_eq!(section(LOG, "2.0.0"), None);
    }

    #[test]
    fn the_changelog_has_this_version() {
        assert!(section(CHANGELOG, env!("CARGO_PKG_VERSION")).is_some());
    }

    #[test]
    fn shows_after_an_upgrade_only() {
        assert!(should_show(Some("1.0.1"), "1.1.0", true));
        assert!(!should_show(Some("1.1.0"), "1.1.0", true));
        assert!(should_show(None, "1.1.0", true)); // upgraded from before the file existed
        assert!(!should_show(None, "1.1.0", false)); // fresh install
    }
}
