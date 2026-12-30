//! "What's new" after an update: this version's section of CHANGELOG.md,
//! built into the app (no network), shown once over WhatsApp, in the account on
//! screen. It waits until the window is visible and the app lock is open, so a
//! locked or tray-only start never pops it up.
//!
//! `whats-new.json` in the config folder remembers the last version shown. A
//! fresh install has nothing to announce and only records its version; an
//! existing install without the file (anything before 1.1.0) is an upgrade.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;
use tauri::{AppHandle, Manager};

const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
const MAX_DELAY_SECS: u64 = 60;
static PENDING: AtomicBool = AtomicBool::new(false);
static NAV_GENERATION: AtomicU64 = AtomicU64::new(0);
static WAKE: OnceLock<(Mutex<u64>, Condvar)> = OnceLock::new();
/// Defines `__zephWhatsNew(info)` on WhatsApp's page, once per page.
const PAGE_JS: &str = concat!(
    "(function(ReleaseNotes){",
    include_str!("../resources/whatsnew.js"),
    "})((function(){var window={};",
    include_str!("../../settings-ui/notes.js"),
    "return window.ReleaseNotes;})());"
);

fn wake() -> &'static (Mutex<u64>, Condvar) {
    WAKE.get_or_init(|| (Mutex::new(0), Condvar::new()))
}

fn signal_wake() {
    let (lock, cvar) = wake();
    let mut seq = lock.lock().unwrap_or_else(|e| e.into_inner());
    *seq = seq.wrapping_add(1);
    cvar.notify_all();
}

/// Signal that an account view navigated or reloaded so a pending "What's new"
/// notice re-evaluates promptly instead of waiting for the full backoff interval.
pub fn note_navigation() {
    NAV_GENERATION.fetch_add(1, Ordering::SeqCst);
    if PENDING.load(Ordering::SeqCst) {
        signal_wake();
    }
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
struct Seen {
    version: String,
}

/// Caches the injected "What's new" script for a single release version so
/// retries reuse the built payload without re-scanning `CHANGELOG` or
/// re-allocating `PAGE_JS` on every tick.
struct PayloadCache {
    version: String,
    section: String,
    lang: Option<crate::i18n::Lang>,
    script: String,
    #[cfg(test)]
    builds: usize,
}

impl PayloadCache {
    fn new(changelog: &str, version: impl Into<String>) -> Option<Self> {
        let version = version.into();
        let section = section(changelog, &version)?;
        Some(Self {
            version,
            section,
            lang: None,
            script: String::new(),
            #[cfg(test)]
            builds: 0,
        })
    }

    fn script_for(&mut self, lang: crate::i18n::Lang) -> &str {
        if self.lang != Some(lang) {
            let info = serde_json::json!({
                "version": self.version,
                "notes": self.section,
                "title": crate::i18n::tr_in(lang, "Novidades desta versão"),
                "ok": crate::i18n::tr_in(lang, "Entendi"),
                "rtl": lang == crate::i18n::Lang::Ar,
            });
            self.script = script(&info);
            self.lang = Some(lang);
            #[cfg(test)]
            {
                self.builds += 1;
            }
        }
        &self.script
    }

    #[cfg(test)]
    fn builds(&self) -> usize {
        self.builds
    }
}

/// Exponential backoff schedule for re-evaluating the injected script while a
/// notice is pending, resetting to 1 second on navigation, view switch, or
/// language change.
struct EvalSchedule {
    attempts: u32,
    last_label: Option<String>,
    last_nav_gen: u64,
    last_lang: Option<crate::i18n::Lang>,
}

impl EvalSchedule {
    fn new(nav_gen: u64) -> Self {
        Self {
            attempts: 0,
            last_label: None,
            last_nav_gen: nav_gen,
            last_lang: None,
        }
    }

    fn next_delay(&self) -> Duration {
        let secs = 1u64
            .checked_shl(self.attempts.min(6))
            .unwrap_or(MAX_DELAY_SECS)
            .min(MAX_DELAY_SECS);
        Duration::from_secs(secs)
    }

    fn reset_if_changed(&mut self, label: &str, nav_gen: u64, lang: crate::i18n::Lang) -> bool {
        let changed = self.last_label.as_deref() != Some(label)
            || self.last_nav_gen != nav_gen
            || self.last_lang != Some(lang);
        if changed {
            self.attempts = 0;
        }
        changed
    }

    fn record_eval(&mut self, label: &str, nav_gen: u64, lang: crate::i18n::Lang) {
        if self.last_label.as_deref() != Some(label) {
            self.last_label = Some(label.to_string());
        }
        self.last_nav_gen = nav_gen;
        self.last_lang = Some(lang);
        self.attempts = self.attempts.saturating_add(1);
    }

    fn note_unavailable(&mut self) {
        self.last_label = None;
        self.attempts = self.attempts.saturating_add(1);
    }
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
    let version = app.package_info().version.to_string();
    let Some(mut payload) = PayloadCache::new(CHANGELOG, version) else {
        return;
    };
    if PENDING.swap(true, Ordering::SeqCst) {
        signal_wake();
        return;
    }
    crate::dlog::log("whats-new: pending");
    let app = app.clone();
    std::thread::spawn(move || {
        let mut sched = EvalSchedule::new(NAV_GENERATION.load(Ordering::SeqCst));
        loop {
            let delay = sched.next_delay();
            let (lock, cvar) = wake();
            {
                let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                let seen_seq = *guard;
                let _ = cvar.wait_timeout_while(guard, delay, |seq| *seq == seen_seq);
            }
            if !PENDING.load(Ordering::SeqCst) {
                return;
            }
            if !crate::lock::is_unlocked(&app) {
                sched.note_unavailable();
                continue;
            }
            let Some(view) = crate::sessions::on_screen(&app) else {
                sched.note_unavailable();
                continue;
            };
            let nav_gen = NAV_GENERATION.load(Ordering::SeqCst);
            let lang = crate::i18n::current();
            let label = view.label().to_string();
            sched.reset_if_changed(&label, nav_gen, lang);
            let _ = view.eval(payload.script_for(lang));
            sched.record_eval(&label, nav_gen, lang);
        }
    });
}

fn script(info: &serde_json::Value) -> String {
    format!("{PAGE_JS}window.__zephWhatsNew&&window.__zephWhatsNew({info});")
}

/// The person closed the notes: never show this version's again.
pub fn seen(app: &AppHandle) {
    if !PENDING.swap(false, Ordering::SeqCst) {
        return;
    }
    signal_wake();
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

    #[test]
    fn payload_cache_builds_once_per_version_and_rebuilds_on_lang_change() {
        assert!(PayloadCache::new(LOG, "9.9.9").is_none());

        let mut cache = PayloadCache::new(LOG, "1.1.0").expect("version section exists");
        assert_eq!(cache.builds(), 0);

        let first = cache.script_for(crate::i18n::Lang::En).to_string();
        assert_eq!(cache.builds(), 1);
        assert!(first.starts_with(PAGE_JS));
        assert!(first.contains("\"version\":\"1.1.0\""));
        assert!(first.contains("\"rtl\":false"));

        // Repeated ticks for the same language reuse the cached payload without rebuilding.
        let second = cache.script_for(crate::i18n::Lang::En);
        assert_eq!(second, first);
        assert_eq!(cache.builds(), 1);

        // Switching language rebuilds once for the new locale.
        let arabic = cache.script_for(crate::i18n::Lang::Ar).to_string();
        assert_eq!(cache.builds(), 2);
        assert!(arabic.contains("\"rtl\":true"));
        assert_eq!(cache.script_for(crate::i18n::Lang::Ar), arabic);
        assert_eq!(cache.builds(), 2);
    }

    #[test]
    fn eval_schedule_backs_off_and_resets_on_navigation_or_view_change() {
        let mut sched = EvalSchedule::new(0);
        let en = crate::i18n::Lang::En;
        let ar = crate::i18n::Lang::Ar;

        let expected_secs = [1, 2, 4, 8, 16, 32, 60, 60];
        for secs in expected_secs {
            assert_eq!(sched.next_delay(), std::time::Duration::from_secs(secs));
            sched.record_eval("wa-default", 0, en);
        }

        // Same view, nav generation, and language keeps the backed-off delay.
        assert!(!sched.reset_if_changed("wa-default", 0, en));
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(60));

        // Navigation / reload resets backoff to 1s.
        assert!(sched.reset_if_changed("wa-default", 1, en));
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(1));
        sched.record_eval("wa-default", 1, en);
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(2));

        // Switching to a different account view resets backoff to 1s.
        assert!(sched.reset_if_changed("wa-work", 1, en));
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(1));
        sched.record_eval("wa-work", 1, en);
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(2));

        // Language change resets backoff to 1s.
        assert!(sched.reset_if_changed("wa-work", 1, ar));
        assert_eq!(sched.next_delay(), std::time::Duration::from_secs(1));
    }
}
