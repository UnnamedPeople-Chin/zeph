//! Account-scoped delivery policy and bounded, content-free session diagnostics.
use crate::i18n::{tr, trf};
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Mutex,
};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Page,
    #[cfg_attr(not(windows), allow(dead_code))]
    WebView2,
    UnreadFallback,
    Visual,
    Test,
}

#[derive(Clone, Serialize)]
pub struct Notice {
    pub id: String,
    pub account_id: String,
    pub source: Source,
    pub time: u64,
    pub status: String,
    pub reason: Option<String>,
    /// Logged while the activity log was paused (issue #99). The delivery logic
    /// still needs the entry (see `finish`), but it is never shown or sent to
    /// the UI.
    #[serde(skip)]
    hidden: bool,
}
#[derive(Default)]
pub struct Recent {
    inner: Mutex<Inner>,
    generation: AtomicU64,
    /// Diagnosis → "Activity this session" is paused (issue #99): new events
    /// are not recorded. Default false, so recording is on.
    paused: AtomicBool,
    #[cfg(windows)]
    delivery_gate: Mutex<()>,
    #[cfg(any(windows, test))]
    lock_clear_generation: AtomicU64,
    #[cfg(any(windows, test))]
    cleared_lock_generation: AtomicU64,
    #[cfg(any(windows, test))]
    locked_group_clear_generation: AtomicU64,
    #[cfg(any(windows, test))]
    cleared_locked_group_generation: AtomicU64,
}
#[cfg(windows)]
struct ActiveToast {
    toast: windows::UI::Notifications::ToastNotification,
    locked_private: bool,
}
#[derive(Default)]
struct Inner {
    delivered: HashMap<String, (String, Instant)>,
    coverage: HashMap<String, VecDeque<(String, Instant)>>,
    seen: HashMap<(String, String), Instant>,
    native: HashSet<String>,
    records: VecDeque<Notice>,
    #[cfg(windows)]
    toasts: crate::notification_queue::NotificationQueue<ActiveToast, 100>,
}
#[cfg(any(windows, test))]
const MESSAGES_TOAST_GROUP: &str = "messages";
#[cfg(any(windows, test))]
const LOCKED_TOAST_GROUP: &str = "locked";

#[cfg(any(windows, test))]
fn toast_group(locked_private: bool) -> &'static str {
    if locked_private {
        LOCKED_TOAST_GROUP
    } else {
        MESSAGES_TOAST_GROUP
    }
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HistoryClear {
    None,
    LockedGroupOnly,
    All,
}

static NEXT: AtomicU64 = AtomicU64::new(1);
pub fn event_id() -> String {
    format!("event-{}", NEXT.fetch_add(1, Ordering::Relaxed))
}
const DEDUP: Duration = Duration::from_secs(60);
pub const FALLBACK_WAIT: Duration = Duration::from_secs(3);
impl Recent {
    pub fn epoch(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }
    fn begin_lock(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        #[cfg(any(windows, test))]
        self.lock_clear_generation
            .fetch_max(generation, Ordering::SeqCst);
        generation
    }
    fn begin_unlock(&self) -> u64 {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        #[cfg(any(windows, test))]
        self.locked_group_clear_generation
            .fetch_max(generation, Ordering::SeqCst);
        generation
    }
    #[cfg(any(windows, test))]
    fn take_history_clear(&self, generation: u64) -> HistoryClear {
        let lock_gen = self.lock_clear_generation.load(Ordering::SeqCst);
        if lock_gen <= generation && self.cleared_lock_generation.load(Ordering::SeqCst) < lock_gen
        {
            self.cleared_lock_generation
                .fetch_max(lock_gen, Ordering::SeqCst);
            let unlock_gen = self
                .locked_group_clear_generation
                .load(Ordering::SeqCst)
                .min(generation);
            self.cleared_locked_group_generation
                .fetch_max(unlock_gen, Ordering::SeqCst);
            return HistoryClear::All;
        }
        let unlock_gen = self.locked_group_clear_generation.load(Ordering::SeqCst);
        if unlock_gen <= generation
            && self.cleared_locked_group_generation.load(Ordering::SeqCst) < unlock_gen
        {
            self.cleared_locked_group_generation
                .fetch_max(unlock_gen, Ordering::SeqCst);
            return HistoryClear::LockedGroupOnly;
        }
        HistoryClear::None
    }
    #[cfg(any(windows, test))]
    fn cancel_pending(&self, label: &str, id: &str, identity: &str) {
        self.finish(label, id, identity, false);
        let mut inner = crate::lock::guard(&self.inner);
        if let Some(n) = inner.records.iter_mut().find(|n| n.id == id) {
            n.status = "suppressed".into();
            n.reason = Some("locked".into());
        }
    }
    fn reserve(&self, label: &str, identity: &str, now: Instant) -> bool {
        let mut i = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        i.seen.retain(|_, t| now.duration_since(*t) <= DEDUP);
        // Bound both memory and burst bookkeeping. IDs are not message content.
        if i.seen.len() >= 2048 {
            i.seen.clear();
        }
        if i.seen.contains_key(&(label.into(), identity.into())) {
            return false;
        }
        i.seen.insert((label.into(), identity.into()), now);
        true
    }
    pub fn notified_since(&self, label: &str, since: Instant) -> bool {
        self.inner
            .lock()
            .unwrap()
            .delivered
            .get(label)
            .is_some_and(|(_, t)| *t >= since)
    }
    pub fn consume_coverage(&self, label: &str, since: Instant) -> bool {
        let mut inner = crate::lock::guard(&self.inner);
        let receipts = inner.coverage.entry(label.into()).or_default();
        while receipts.front().is_some_and(|(_, time)| *time < since) {
            receipts.pop_front();
        }
        receipts.pop_front().is_some()
    }
    pub fn native_ready(&self, label: &str) -> bool {
        crate::lock::guard(&self.inner).native.contains(label)
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn set_native(&self, label: &str, ready: bool) {
        let mut i = crate::lock::guard(&self.inner);
        if ready {
            i.native.insert(label.into());
        } else {
            i.native.remove(label);
        }
    }
    pub fn recording(&self) -> bool {
        !self.paused.load(Ordering::Relaxed)
    }
    pub fn set_recording(&self, on: bool) {
        self.paused.store(!on, Ordering::Relaxed);
    }
    pub fn clear_records(&self) {
        // Entries the delivery logic still depends on stay, but invisible.
        for n in crate::lock::guard(&self.inner).records.iter_mut() {
            n.hidden = true;
        }
    }
    pub fn records(&self) -> Vec<Notice> {
        self.inner
            .lock()
            .unwrap()
            .records
            .iter()
            .rev()
            .filter(|n| !n.hidden)
            .cloned()
            .collect()
    }
    fn record(&self, label: &str, id: &str, source: Source, status: &str, reason: Option<&str>) {
        let hidden = !self.recording();
        let mut i = crate::lock::guard(&self.inner);
        i.records.push_back(Notice {
            id: id.into(),
            account_id: crate::accounts::id_from_label(label).unwrap_or("").into(),
            source,
            time: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            status: status.into(),
            reason: reason.map(str::to_string),
            hidden,
        });
        while i.records.len() > 100 {
            i.records.pop_front();
        }
    }
    fn finish(&self, label: &str, id: &str, identity: &str, success: bool) {
        let mut i = crate::lock::guard(&self.inner);
        let success = success && !i.records.iter().any(|r| r.id == id && r.status == "failed");
        let real_source = i
            .records
            .iter()
            .find(|r| r.id == id)
            .is_none_or(|r| matches!(r.source, Source::Page | Source::WebView2));
        if success && real_source {
            let receipts = i.coverage.entry(label.into()).or_default();
            receipts.push_back((id.into(), Instant::now()));
            while receipts.len() > 256 {
                receipts.pop_front();
            }
            i.delivered
                .insert(label.into(), (id.into(), Instant::now()));
        } else if !success {
            if let Some(receipts) = i.coverage.get_mut(label) {
                receipts.retain(|(key, _)| key != id);
            }
            i.seen.remove(&(label.into(), identity.into()));
            if i.delivered.get(label).is_some_and(|(last, _)| last == id) {
                i.delivered.remove(label);
            }
        }
        if let Some(r) = i.records.iter_mut().find(|r| r.id == id) {
            r.status = if success { "submitted" } else { "failed" }.into();
            r.reason = if success {
                None
            } else {
                Some("windows_rejected".into())
            };
        }
    }
    #[cfg_attr(not(windows), allow(dead_code))]
    fn lifecycle(&self, id: &str, status: &str) {
        if let Some(r) = self
            .inner
            .lock()
            .unwrap()
            .records
            .iter_mut()
            .find(|r| r.id == id)
        {
            r.status = status.into();
        }
    }
}

pub fn fallback_due(previous: Option<u32>, now: u32, focused: bool, settled: bool) -> bool {
    settled && matches!(previous,Some(p)if now>p) && !focused
}
pub fn fallback_text(n: u32) -> (String, String) {
    (
        tr("Nova mensagem").into_owned(),
        if n == 1 {
            tr("Você tem uma nova mensagem.").into_owned()
        } else {
            trf("Você tem novas mensagens em {0} conversas.", &[&n])
        },
    )
}

pub fn suppression(
    s: &crate::settings::Settings,
    unlocked: bool,
    focused: bool,
    active: bool,
    source: Source,
    muted: Option<bool>,
) -> Option<&'static str> {
    if !unlocked && !s.notify_when_locked {
        return Some("locked");
    }
    if !s.notifications {
        return Some("notifications_disabled");
    }
    if source != Source::Test && crate::settings::quiet_now(s) {
        return Some("quiet_hours");
    }
    if source != Source::Test && focused && !s.notify_when_focused {
        return Some("foreground_disabled");
    }
    if source != Source::Test && active && focused && !s.notify_active_chat {
        return Some("active_chat_disabled");
    }
    if source == Source::Visual && s.respect_muted {
        match muted {
            Some(false) => {}
            Some(true) => return Some("muted"),
            None => return Some("mute_state_unknown"),
        }
    }
    None
}

/// While the app is locked (and `notify_when_locked` is enabled), scrub all
/// sender, account, message, and avatar details into a generic private alert.
fn delivery_content(
    unlocked: bool,
    title: String,
    body: String,
    icon: Option<std::path::PathBuf>,
) -> (String, String, Option<std::path::PathBuf>) {
    if unlocked {
        (title, body, icon)
    } else {
        (
            "Zeph".to_string(),
            tr("Você tem uma nova mensagem.").into_owned(),
            None,
        )
    }
}

#[cfg(any(windows, test))]
fn delivery_still_allowed(unlocked: bool, locked_private: bool, same_epoch: bool) -> bool {
    same_epoch && (unlocked || locked_private)
}

/// Validate a page-side notification handle (`p-<seq>`) before passing it
/// back to `webview.eval` on toast activation/dismissal.
pub fn sanitize_page_id(nid: Option<&str>) -> Option<String> {
    let s = nid?;
    if s.is_empty() || s.len() > 32 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        return None;
    }
    Some(s.to_string())
}

pub fn from_page(
    app: &AppHandle,
    label: &str,
    title: &str,
    body: &str,
    icon: Option<&str>,
    epoch: Option<u64>,
    nid: Option<&str>,
) {
    let page_id = sanitize_page_id(nid);
    let recent = app.state::<Recent>();
    if epoch.is_some_and(|e| e != recent.epoch()) {
        recent.record(
            label,
            &event_id(),
            Source::Page,
            "suppressed",
            Some("locked"),
        );
        crate::dlog::log("notification: stale page event suppressed after lock transition");
        #[cfg(windows)]
        if let Some(nid) = page_id.as_deref() {
            dispatch_page_action(app, label, nid, "closed");
        }
        return;
    }
    deliver_event(
        app,
        label,
        title,
        body,
        icon,
        Source::Page,
        &event_id(),
        false,
        None,
        page_id,
    );
}
/// Advance again on unlock so work detected during initial locked startup
/// cannot become deliverable merely because authentication just completed.
/// On Windows, remove only generic locked-screen placeholder notifications so
/// unread real Action Center notifications stay intact.
pub fn on_unlock(app: &AppHandle) {
    let recent = app.state::<Recent>();
    let generation = recent.begin_unlock();
    #[cfg(not(windows))]
    let _ = generation;
    #[cfg(windows)]
    {
        let locked_toasts: Vec<windows::UI::Notifications::ToastNotification> = {
            let mut inner = crate::lock::guard(&recent.inner);
            inner
                .toasts
                .take_where(|active| active.locked_private)
                .into_iter()
                .map(|active| active.toast)
                .collect()
        };
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let recent = handle.state::<Recent>();
            let _gate = crate::lock::guard(&recent.delivery_gate);
            use windows::{core::HSTRING, UI::Notifications::ToastNotificationManager};
            if !locked_toasts.is_empty() {
                let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
                    &handle.config().identifier,
                ));
                if let Ok(notifier) = notifier {
                    for toast in locked_toasts {
                        let _ = notifier.Hide(&toast);
                    }
                }
            }
            clear_history_before_delivery(&handle, generation);
        });
    }
}

pub fn from_account(
    app: &AppHandle,
    label: &str,
    title: &str,
    body: &str,
    icon: Option<&str>,
    source: Source,
) {
    from_event(
        app,
        label,
        title,
        body,
        icon,
        source,
        &event_id(),
        false,
        None,
    );
}

#[allow(clippy::too_many_arguments)]
pub fn from_event(
    app: &AppHandle,
    label: &str,
    title: &str,
    body: &str,
    icon: Option<&str>,
    source: Source,
    identity: &str,
    active: bool,
    muted: Option<bool>,
) {
    deliver_event(
        app, label, title, body, icon, source, identity, active, muted, None,
    );
}

#[allow(clippy::too_many_arguments)]
fn deliver_event(
    app: &AppHandle,
    label: &str,
    title: &str,
    body: &str,
    icon: Option<&str>,
    source: Source,
    identity: &str,
    active: bool,
    muted: Option<bool>,
    page_id: Option<String>,
) {
    #[cfg(windows)]
    let focused = crate::sessions::account_focused(app, label);
    #[cfg(not(windows))]
    let focused = if crate::sessions::enabled() {
        // One shared window: only the selected account counts as being looked at.
        crate::sessions::account_focused(app, label)
    } else {
        app.get_webview(label).is_some_and(|v| {
            v.window().is_focused().unwrap_or(false) && v.window().is_visible().unwrap_or(false)
        })
    };
    let s = crate::settings::load(app);
    let unlocked = crate::lock::is_unlocked(app);
    let id = event_id();
    let r = app.state::<Recent>();
    // Per-account switch (issues #118, #103). Tests from Settings still show.
    let account_off = (source != Source::Test
        && !crate::accounts::notifications_on(&crate::accounts::load(app), label))
    .then_some("account_notifications_disabled");
    if let Some(reason) =
        account_off.or_else(|| suppression(&s, unlocked, focused, active, source, muted))
    {
        r.record(label, &id, source, "suppressed", Some(reason));
        crate::dlog::log(&format!("notification: {source:?} suppressed ({reason})"));
        #[cfg(windows)]
        {
            if source == Source::WebView2 {
                crate::window::native_report(app, identity, "discard");
            } else if source == Source::Page {
                if let Some(nid) = page_id.as_deref() {
                    dispatch_page_action(app, label, nid, "closed");
                }
            }
        }
        #[cfg(not(windows))]
        let _ = page_id;
        return;
    }
    if !r.reserve(label, identity, Instant::now()) {
        #[cfg(windows)]
        if source == Source::Page {
            if let Some(nid) = page_id.as_deref() {
                dispatch_page_action(app, label, nid, "closed");
            }
        }
        #[cfg(not(windows))]
        let _ = page_id;
        return;
    }
    r.record(label, &id, source, "pending", None);
    let locked_private = !unlocked;
    let title: String = title.chars().take(256).collect();
    let body: String = body.chars().take(4096).collect();
    let icon = if unlocked {
        icon.and_then(|b64| crate::notif_icon::store(app, b64))
    } else {
        None
    };
    // On Windows the account is named next to the picture (`toast_picture`).
    let title = if cfg!(windows) && icon.is_some() {
        title
    } else {
        attributed_title(app, label, &title)
    };
    let (title, body, icon) = delivery_content(unlocked, title, body, icon);
    #[cfg(windows)]
    let page_id = if unlocked {
        page_id
    } else {
        if let Some(nid) = page_id.as_deref() {
            dispatch_page_action(app, label, nid, "closed");
        }
        None
    };
    #[cfg(windows)]
    windows_toast(
        app,
        &title,
        &body,
        icon,
        Some(label.into()),
        Some(Delivery {
            label: label.into(),
            id,
            identity: identity.into(),
            native: source == Source::WebView2,
            page_id,
        }),
        false,
        locked_private,
    );
    #[cfg(not(windows))]
    {
        let _ = (page_id, locked_private);
        r.finish(
            label,
            &id,
            identity,
            os_notify(app, &title, &body, icon.as_deref()),
        );
    }
}
fn account_name(f: &crate::accounts::AccountsFile, label: &str) -> Option<String> {
    let id = crate::accounts::id_from_label(label)?;
    f.accounts
        .iter()
        .find(|a| a.id == id)
        .map(|a| a.name.clone())
}
fn attributed_title(app: &AppHandle, label: &str, title: &str) -> String {
    let f = crate::accounts::load(app);
    match account_name(&f, label) {
        Some(name) if f.accounts.len() > 1 => format!("{name}: {title}"),
        _ => title.into(),
    }
}

pub fn unread_increased(app: &AppHandle, label: &str, n: u32) {
    let app = app.clone();
    let label = label.to_string();
    let started = Instant::now();
    let epoch = app.state::<Recent>().epoch();
    std::thread::spawn(move || {
        std::thread::sleep(FALLBACK_WAIT);
        if app.state::<Recent>().epoch() != epoch
            || (!crate::lock::is_unlocked(&app) && !crate::settings::load(&app).notify_when_locked)
        {
            return;
        }
        if app
            .state::<Recent>()
            .notified_since(&label, started - Duration::from_secs(5))
        {
            return;
        }
        let unread = crate::accounts::id_from_label(&label).is_some_and(|id| {
            app.state::<crate::accounts::UnreadMap>()
                .lock()
                .unwrap()
                .get(id)
                .is_some_and(|c| *c >= n)
        });
        if unread {
            let (t, b) = fallback_text(n);
            from_account(&app, &label, &t, &b, None, Source::UnreadFallback);
        }
    });
}

pub fn visual_signal(
    app: &AppHandle,
    label: &str,
    identity: &str,
    active: bool,
    muted: Option<bool>,
) {
    let app = app.clone();
    let label = label.to_string();
    let identity: String = identity.chars().take(180).collect();
    // The queue is bounded by the adapter's batch/rate limit; native delivery
    // gets first refusal. No content is taken from the DOM or kept in history.
    let epoch = app.state::<Recent>().epoch();
    tauri::async_runtime::spawn(async move {
        let start = Instant::now();
        tokio::time::sleep(Duration::from_millis(1800)).await;
        if app.state::<Recent>().epoch() != epoch
            || (!crate::lock::is_unlocked(&app) && !crate::settings::load(&app).notify_when_locked)
        {
            return;
        }
        if app
            .state::<Recent>()
            .consume_coverage(&label, start - Duration::from_millis(300))
        {
            return;
        }
        from_event(
            &app,
            &label,
            tr("Nova mensagem").as_ref(),
            tr("Você recebeu uma mensagem no WhatsApp.").as_ref(),
            None,
            Source::Visual,
            &format!("visual:{identity}"),
            active,
            muted,
        );
    });
}

pub fn show(app: &AppHandle, title: &str, body: &str) {
    show_with_icon(app, title, body, None);
}

/// A notice about an app update. On Windows, clicking the toast opens
/// Settings → Updates; the other platforms' notification plugin has no click
/// callback, so there the tray item "Update to X" leads to the same page.
pub fn show_update(app: &AppHandle, title: &str, body: &str) {
    if !crate::lock::is_unlocked(app) {
        return;
    }
    #[cfg(windows)]
    windows_toast(app, title, body, None, None, None, true, false);
    #[cfg(not(windows))]
    show(app, title, body);
}
pub fn show_for_account(app: &AppHandle, label: &str, title: &str, body: &str) {
    if !crate::lock::is_unlocked(app) {
        return;
    }
    #[cfg(windows)]
    windows_toast(
        app,
        title,
        body,
        None,
        Some(label.into()),
        None,
        false,
        false,
    );
    #[cfg(not(windows))]
    {
        let _ = label;
        show(app, title, body);
    }
}
pub fn show_with_icon(app: &AppHandle, title: &str, body: &str, icon: Option<&Path>) {
    if !crate::lock::is_unlocked(app) {
        return;
    }
    #[cfg(windows)]
    windows_toast(
        app,
        title,
        body,
        icon.map(Path::to_path_buf),
        None,
        None,
        false,
        false,
    );
    #[cfg(not(windows))]
    {
        let _ = os_notify(app, title, body, icon);
    }
}

/// The desktop file id GNOME and KDE match a notification to, without the
/// `.desktop` suffix. It must be the name of the desktop file the package
/// installed, or GNOME treats the sender as an unknown app and lists the
/// notification without ever showing a banner (issue #119).
/// - Flatpak: the Flatpak id.
/// - AppImage: `zeph`, the entry `install.sh` writes.
/// - Otherwise (.deb/.rpm): `Zeph`, named after Tauri's productName.
#[cfg(any(target_os = "linux", test))]
fn desktop_entry(flatpak_id: Option<&str>, appimage: bool) -> String {
    match (flatpak_id, appimage) {
        (Some(id), _) => id.to_string(),
        (None, true) => "zeph".to_string(),
        (None, false) => "Zeph".to_string(),
    }
}

/// Linux: send through notify-rust directly so the notification names its
/// desktop file (`desktop-entry`), uses normal urgency and the instant-message
/// category. The notification plugin sends none of these.
#[cfg(target_os = "linux")]
fn os_notify(_app: &AppHandle, title: &str, body: &str, icon: Option<&Path>) -> bool {
    use notify_rust::{Hint, Notification, Urgency};
    let mut n = Notification::new();
    n.appname("Zeph")
        .summary(title)
        .body(body)
        .hint(Hint::DesktopEntry(desktop_entry(
            crate::settings::flatpak_id().as_deref(),
            std::env::var_os("APPIMAGE").is_some(),
        )))
        .hint(Hint::Urgency(Urgency::Normal))
        .hint(Hint::Category("im.received".into()));
    match icon {
        Some(p) => n.icon(&p.to_string_lossy()),
        None => n.auto_icon(),
    };
    match n.show() {
        Ok(_) => true,
        Err(e) => {
            crate::dlog::log(&format!("notification: desktop service refused it ({e})"));
            false
        }
    }
}

/// macOS: the notification plugin.
#[cfg(target_os = "macos")]
fn os_notify(app: &AppHandle, title: &str, body: &str, icon: Option<&Path>) -> bool {
    use tauri_plugin_notification::NotificationExt;
    let mut b = app.notification().builder().title(title).body(body);
    if let Some(p) = icon {
        b = b.icon(p.to_string_lossy());
    }
    b.show().is_ok()
}
#[derive(Clone)]
#[cfg(windows)]
struct Delivery {
    label: String,
    id: String,
    identity: String,
    native: bool,
    page_id: Option<String>,
}

#[cfg(windows)]
fn dispatch_page_action(app: &AppHandle, label: &str, nid: &str, action: &str) {
    if action == "clicked" && !crate::lock::is_unlocked(app) {
        return;
    }
    let (Ok(id_json), Ok(act_json)) = (serde_json::to_string(nid), serde_json::to_string(action))
    else {
        return;
    };
    let handle = app.clone();
    let label = label.to_string();
    let script =
        format!("window.__zephNotifAction&&window.__zephNotifAction({id_json},{act_json})");
    let _ = app.run_on_main_thread(move || {
        if let Some(view) = handle.get_webview(&label) {
            let _ = view.eval(&script);
        }
    });
}

#[cfg_attr(not(windows), allow(dead_code))]
fn escape_xml(s: &str) -> String {
    s.chars().filter(|c| matches!(*c, '\t'|'\n'|'\r'|'\u{20}'..='\u{d7ff}'|'\u{e000}'..='\u{fffd}'|'\u{10000}'..='\u{10ffff}')).collect::<String>().replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

/// The last line of a toast: the chat's picture, about as tall as the text, and
/// the account. In the toast's own picture slot Windows draws it large, before
/// the message.
#[cfg_attr(not(windows), allow(dead_code))]
fn toast_picture(url: &str, account: &str) -> String {
    format!("<group><subgroup hint-weight=\"1\"><image hint-crop=\"circle\" hint-removeMargin=\"true\" src=\"{}\"/></subgroup><subgroup hint-weight=\"12\" hint-textStacking=\"center\"><text hint-style=\"captionSubtle\">{}</text></subgroup></group>", escape_xml(url), escape_xml(account))
}

/// Toast XML for a message. Windows plays its default notification sound unless
/// the XML carries a silent audio element; Settings → Notifications →
/// Notification sound decides that.
#[cfg_attr(not(windows), allow(dead_code))]
fn toast_xml(title: &str, body: &str, image: &str, silent: bool) -> String {
    let audio = if silent {
        "<audio silent=\"true\"/>"
    } else {
        ""
    };
    format!("<toast><visual><binding template=\"ToastGeneric\"><text>{}</text><text>{}</text>{image}</binding></visual>{audio}</toast>", escape_xml(title), escape_xml(body))
}

#[cfg(windows)]
fn clear_history_before_delivery(app: &AppHandle, generation: u64) {
    use windows::{core::HSTRING, UI::Notifications::ToastNotificationManager};
    let action = app.state::<Recent>().take_history_clear(generation);
    if action == HistoryClear::None {
        return;
    }
    if let Ok(history) = ToastNotificationManager::History() {
        let app_id = HSTRING::from(&app.config().identifier);
        match action {
            HistoryClear::All => {
                let _ = history.ClearWithId(&app_id);
            }
            HistoryClear::LockedGroupOnly => {
                let _ = history.RemoveGroupWithId(&HSTRING::from(LOCKED_TOAST_GROUP), &app_id);
            }
            HistoryClear::None => {}
        }
    }
}

/// Called immediately on lock. Old asynchronous work must remain cancelled
/// even if the user unlocks before its timer or icon conversion finishes.
pub fn on_lock(app: &AppHandle) {
    let recent = app.state::<Recent>();
    let generation = recent.begin_lock();
    #[cfg(not(windows))]
    let _ = generation;
    #[cfg(windows)]
    {
        let toasts = std::mem::take(&mut crate::lock::guard(&recent.inner).toasts);
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let recent = handle.state::<Recent>();
            let _gate = crate::lock::guard(&recent.delivery_gate);
            use windows::{core::HSTRING, UI::Notifications::ToastNotificationManager};
            if let Ok(notifier) = ToastNotificationManager::CreateToastNotifierWithId(
                &HSTRING::from(&handle.config().identifier),
            ) {
                for active in toasts.into_values() {
                    let _ = notifier.Hide(&active.toast);
                }
            }
            clear_history_before_delivery(&handle, generation);
        });
    }
}

/// Deliver a held WebView2 notification on the UI thread, with the picture the
/// page supplied (if any). The same `from_event` path as an immediate delivery.
#[cfg(windows)]
fn deliver_held(app: &AppHandle, held: crate::native_icon::Held, icon: Option<String>) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        from_event(
            &handle,
            &held.label,
            &held.title,
            &held.body,
            icon.as_deref(),
            Source::WebView2,
            &held.identity,
            false,
            None,
        );
    });
}

/// A native notification whose picture the page must supply: hold it until
/// `native_icon_arrived` or the deadline, whichever is first.
#[cfg(windows)]
pub fn native_hold(app: &AppHandle, held: crate::native_icon::Held) {
    use crate::native_icon::{Arrival, Broker, WAIT};
    match app.state::<Broker>().native_arrived(held, Instant::now()) {
        Arrival::Ready(held, icon) => deliver_held(app, held, icon),
        Arrival::Wait(token) => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(WAIT).await;
                if let Some(held) = app.state::<Broker>().expire(token) {
                    crate::dlog::log("notification: page picture did not arrive in time");
                    deliver_held(&app, held, None);
                }
            });
        }
    }
}

#[cfg(windows)]
pub fn native_icon_arrived(
    app: &AppHandle,
    label: &str,
    title: &str,
    body: &str,
    icon: Option<String>,
) {
    if let Some((held, icon)) = app.state::<crate::native_icon::Broker>().icon_arrived(
        label,
        title,
        body,
        icon,
        Instant::now(),
    ) {
        deliver_held(app, held, icon);
    }
}

#[cfg(windows)]
pub fn cancel_native(app: &AppHandle, identity: &str) {
    // CloseRequested runs on the WebView2 UI thread. WinRT history removal
    // can wait for Shell callbacks; never do that in this browser callback.
    let handle = app.clone();
    let identity = identity.to_string();
    tauri::async_runtime::spawn_blocking(move || {
        use windows::{core::HSTRING, UI::Notifications::ToastNotificationManager};
        if let Ok(history) = ToastNotificationManager::History() {
            let tag = HSTRING::from(&identity);
            let app_id = HSTRING::from(&handle.config().identifier);
            let _ =
                history.RemoveGroupedTagWithId(&tag, &HSTRING::from(MESSAGES_TOAST_GROUP), &app_id);
            let _ =
                history.RemoveGroupedTagWithId(&tag, &HSTRING::from(LOCKED_TOAST_GROUP), &app_id);
        }
        native_report_if_needed(&handle, &identity, "closed");
    });
}

#[cfg(windows)]
fn native_report_if_needed(app: &AppHandle, id: &str, status: &str) {
    crate::window::native_report(app, id, status);
}

#[cfg(windows)]
#[allow(clippy::too_many_arguments)]
fn windows_toast(
    app: &AppHandle,
    title: &str,
    body: &str,
    icon: Option<std::path::PathBuf>,
    account: Option<String>,
    delivery: Option<Delivery>,
    open_updates: bool,
    locked_private: bool,
) {
    use windows::{
        core::{IInspectable, HSTRING},
        Data::Xml::Dom::XmlDocument,
        Foundation::TypedEventHandler,
        UI::Notifications::{
            ToastDismissedEventArgs, ToastFailedEventArgs, ToastNotification,
            ToastNotificationManager,
        },
    };
    let settings = crate::settings::load(app);
    // A sound file of the user's own is played by Zeph, over a silent toast.
    let custom_sound = crate::sound::custom(&settings);
    let silent = !settings.notification_sound || custom_sound.is_some();
    let app = app.clone();
    let title = title.to_string();
    let body = body.to_string();
    let epoch = app.state::<Recent>().epoch();
    let toast_key = delivery
        .as_ref()
        .map(|d| d.id.clone())
        .unwrap_or_else(event_id);
    std::thread::spawn(move || {
        let recent = app.state::<Recent>();
        let _gate = crate::lock::guard(&recent.delivery_gate);
        let still_allowed = || {
            delivery_still_allowed(
                crate::lock::is_unlocked(&app),
                locked_private,
                app.state::<Recent>().epoch() == epoch,
            )
        };
        if !still_allowed() {
            if let Some(d) = &delivery {
                app.state::<Recent>()
                    .cancel_pending(&d.label, &d.id, &d.identity);
                if d.native {
                    crate::window::native_report(&app, &d.identity, "discard");
                } else if let Some(nid) = d.page_id.as_deref() {
                    dispatch_page_action(&app, &d.label, nid, "closed");
                }
            }
            return;
        }
        clear_history_before_delivery(&app, epoch);
        let send = (|| -> windows::core::Result<ToastNotification> {
            let document = XmlDocument::new()?;
            let image = icon
                .as_ref()
                .and_then(|p| tauri::Url::from_file_path(p).ok())
                .map(|u| {
                    let name = account
                        .as_deref()
                        .and_then(|label| account_name(&crate::accounts::load(&app), label));
                    toast_picture(u.as_str(), name.as_deref().unwrap_or("Zeph"))
                })
                .unwrap_or_default();
            document.LoadXml(&HSTRING::from(toast_xml(&title, &body, &image, silent)))?;
            let toast = ToastNotification::CreateToastNotification(&document)?;
            if let Some(d) = &delivery {
                toast.SetTag(&HSTRING::from(
                    d.identity.chars().take(64).collect::<String>(),
                ))?;
                toast.SetGroup(&HSTRING::from(toast_group(locked_private)))?;
            }
            let click = app.clone();
            let clicked = delivery.clone();
            toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(
                move |_, _| {
                    if let Some(d) = &clicked {
                        click.state::<Recent>().lifecycle(&d.id, "activated");
                        if d.native && !locked_private && crate::lock::is_unlocked(&click) {
                            crate::window::native_report(&click, &d.identity, "clicked");
                        }
                    }
                    if open_updates {
                        crate::update_service::open_updates(&click);
                    } else if let Some(label) = &account {
                        crate::window::show_account(&click, label);
                    } else {
                        crate::window::show_main(&click);
                    }
                    if let Some(d) = &clicked {
                        if let Some(nid) = d.page_id.as_deref() {
                            dispatch_page_action(&click, &d.label, nid, "clicked");
                        }
                    }
                    Ok(())
                },
            ))?;
            let dismiss = app.clone();
            let dismissed = delivery.clone();
            let dismissed_key = toast_key.clone();
            toast.Dismissed(&TypedEventHandler::<
                ToastNotification,
                ToastDismissedEventArgs,
            >::new(move |_, _| {
                if let Some(d) = &dismissed {
                    let r = dismiss.state::<Recent>();
                    r.lifecycle(&d.id, "dismissed");
                    if d.native {
                        crate::window::native_report(&dismiss, &d.identity, "closed");
                    } else if let Some(nid) = d.page_id.as_deref() {
                        dispatch_page_action(&dismiss, &d.label, nid, "closed");
                    }
                }
                let retired = dismiss
                    .state::<Recent>()
                    .inner
                    .lock()
                    .unwrap()
                    .toasts
                    .remove(&dismissed_key);
                drop(retired);
                Ok(())
            }))?;
            let fail = app.clone();
            let failed = delivery.clone();
            let failed_key = toast_key.clone();
            toast.Failed(
                &TypedEventHandler::<ToastNotification, ToastFailedEventArgs>::new(move |_, _| {
                    if let Some(d) = &failed {
                        let r = fail.state::<Recent>();
                        r.finish(&d.label, &d.id, &d.identity, false);
                        if d.native {
                            crate::window::native_report(&fail, &d.identity, "discard");
                        } else if let Some(nid) = d.page_id.as_deref() {
                            dispatch_page_action(&fail, &d.label, nid, "closed");
                        }
                    }
                    let retired = fail
                        .state::<Recent>()
                        .inner
                        .lock()
                        .unwrap()
                        .toasts
                        .remove(&failed_key);
                    drop(retired);
                    crate::dlog::log("notification: Windows reported asynchronous failure");
                    Ok(())
                }),
            )?;
            if !still_allowed() {
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x800704C7u32 as i32,
                )));
            }
            let notifier = ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(
                &app.config().identifier,
            ))?;
            notifier.Show(&toast)?;
            if !still_allowed() {
                let _ = notifier.Hide(&toast);
                return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                    0x800704C7u32 as i32,
                )));
            }
            if let Some(file) = &custom_sound {
                crate::sound::play(file);
            }
            Ok(toast)
        })();
        if let Ok(toast) = &send {
            let retired = {
                let mut inner = crate::lock::guard(&recent.inner);
                if still_allowed() {
                    inner.toasts.insert(
                        toast_key,
                        ActiveToast {
                            toast: toast.clone(),
                            locked_private,
                        },
                    )
                } else {
                    None
                }
            };
            drop(retired); // Never release an external COM object while holding our state lock.
        }
        if let Some(d) = &delivery {
            let recent = app.state::<Recent>();
            if !still_allowed() {
                recent.cancel_pending(&d.label, &d.id, &d.identity);
            } else {
                recent.finish(&d.label, &d.id, &d.identity, send.is_ok());
            }
            if d.native {
                crate::window::native_report(
                    &app,
                    &d.identity,
                    if send.is_ok() && still_allowed() {
                        "shown"
                    } else {
                        "discard"
                    },
                );
            } else if send.is_err() || !still_allowed() {
                if let Some(nid) = d.page_id.as_deref() {
                    dispatch_page_action(&app, &d.label, nid, "closed");
                }
            }
        }
        if let Err(error) = &send {
            crate::dlog::log(&format!("notification: HRESULT={:#x}", error.code().0));
        }
        crate::dlog::log(if send.is_ok() {
            "notification: submitted to Windows (banner visibility unconfirmed)"
        } else {
            "notification: Windows rejected delivery"
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn desktop_entry_names_the_installed_desktop_file() {
        assert_eq!(
            desktop_entry(Some("io.github.unnamedpeoplechin.zeph"), false),
            "io.github.unnamedpeoplechin.zeph"
        );
        assert_eq!(desktop_entry(None, true), "zeph");
        assert_eq!(desktop_entry(None, false), "Zeph");
    }
    #[test]
    fn notification_xml_cannot_be_broken_by_message_content() {
        assert_eq!(escape_xml("<&\"'\0"), "&lt;&amp;&quot;&apos;");
    }
    #[test]
    fn the_picture_is_a_small_last_line_with_the_account() {
        let xml = toast_xml(
            "Bob",
            "hi",
            &toast_picture("file:///a&b.png", "Work <1>"),
            false,
        );
        assert!(xml.contains("<text>hi</text><group>"));
        assert!(xml.contains("src=\"file:///a&amp;b.png\""));
        assert!(xml.contains("Work &lt;1&gt;</text>"));
        assert!(!xml.contains("appLogoOverride"));
    }
    #[test]
    fn toast_sound_obeys_the_setting() {
        let loud = toast_xml("Bob", "hi", "", false);
        assert!(!loud.contains("silent"));
        let quiet = toast_xml("Bob", "hi", "", true);
        assert!(quiet.contains("<audio silent=\"true\"/>"));
        assert!(quiet.contains("<text>Bob</text><text>hi</text>"));
    }
    #[test]
    fn each_real_receipt_covers_only_one_visual_signal() {
        let r = Recent::default();
        let t = Instant::now();
        r.record("wa-a", "one", Source::WebView2, "pending", None);
        r.finish("wa-a", "one", "native-1", true);
        assert!(r.consume_coverage("wa-a", t));
        assert!(!r.consume_coverage("wa-a", t));
        r.record("wa-a", "visual", Source::Visual, "pending", None);
        r.finish("wa-a", "visual", "visual-2", true);
        assert!(!r.consume_coverage("wa-a", t));
    }
    #[test]
    fn paused_log_hides_new_events_and_clear_hides_old_ones() {
        let r = Recent::default();
        r.record("wa-a", "one", Source::Page, "pending", None);
        assert_eq!(r.records().len(), 1);
        r.set_recording(false);
        r.record("wa-a", "two", Source::Page, "pending", None);
        assert_eq!(r.records().len(), 1, "nothing new while paused");
        r.set_recording(true);
        r.record("wa-a", "three", Source::Page, "pending", None);
        assert_eq!(r.records().len(), 2);
        r.clear_records();
        assert!(r.records().is_empty());
        r.record("wa-a", "four", Source::Page, "pending", None);
        assert_eq!(r.records().len(), 1);
    }
    #[test]
    fn asynchronous_failure_removes_the_delivery_receipt() {
        let r = Recent::default();
        let t = Instant::now();
        r.record("wa-a", "one", Source::WebView2, "pending", None);
        r.finish("wa-a", "one", "native-1", true);
        r.finish("wa-a", "one", "native-1", false);
        assert!(!r.consume_coverage("wa-a", t));
        assert!(!r.notified_since("wa-a", t));
        r.finish("wa-a", "one", "native-1", true);
        assert!(!r.notified_since("wa-a", t));
    }
    #[test]
    fn failed_delivery_does_not_cover_fallback_and_can_retry() {
        let r = Recent::default();
        let t = Instant::now();
        assert!(r.reserve("wa-a", "id", t));
        r.record("wa-a", "receipt", Source::Page, "pending", None);
        r.finish("wa-a", "receipt", "id", false);
        assert!(!r.notified_since("wa-a", t));
        assert!(r.reserve("wa-a", "id", t));
    }
    #[test]
    fn identity_is_account_scoped_and_repeated_content_does_not_matter() {
        let r = Recent::default();
        let t = Instant::now();
        assert!(r.reserve("wa-a", "msg1", t));
        assert!(!r.reserve("wa-a", "msg1", t));
        assert!(r.reserve("wa-a", "msg2", t));
        assert!(r.reserve("wa-b", "msg1", t));
    }
    #[test]
    fn success_covers_only_its_account() {
        let r = Recent::default();
        let t = Instant::now();
        r.finish("wa-a", "r", "i", true);
        assert!(r.notified_since("wa-a", t));
        assert!(!r.notified_since("wa-b", t));
    }
    #[test]
    fn foreground_and_active_default_to_enabled() {
        let s = crate::settings::Settings::default();
        assert_eq!(
            suppression(&s, true, true, true, Source::Visual, Some(false)),
            None
        );
    }
    #[test]
    fn silence_lock_and_unknown_are_conservative() {
        let s = crate::settings::Settings::default();
        assert_eq!(
            suppression(&s, false, true, true, Source::Visual, Some(false)),
            Some("locked")
        );
        assert_eq!(
            suppression(&s, true, true, true, Source::Visual, None),
            Some("mute_state_unknown")
        );
        assert_eq!(
            suppression(&s, true, true, true, Source::Visual, Some(true)),
            Some("muted")
        );
    }
    #[test]
    fn settings_can_suppress_foreground_or_current_chat() {
        let mut s = crate::settings::Settings {
            notify_active_chat: false,
            ..Default::default()
        };
        assert_eq!(
            suppression(&s, true, true, true, Source::Visual, Some(false)),
            Some("active_chat_disabled")
        );
        s.notify_when_focused = false;
        assert_eq!(
            suppression(&s, true, true, false, Source::Page, None),
            Some("foreground_disabled")
        );
    }
    #[test]
    fn history_is_bounded_and_has_no_content() {
        let r = Recent::default();
        for _ in 0..150 {
            r.record("wa-a", "id", Source::Page, "pending", None);
        }
        assert_eq!(r.records().len(), 100);
        let value = serde_json::to_value(r.records()).unwrap();
        assert!(value[0].get("body").is_none());
    }
    #[test]
    fn old_unread_fallback_requires_settled_background_increase() {
        assert!(fallback_due(Some(1), 2, false, true));
        assert!(!fallback_due(None, 2, false, true));
        assert!(!fallback_due(Some(1), 2, true, true));
        assert!(!fallback_due(Some(1), 2, false, false));
    }
    #[test]
    fn lock_generation_invalidates_queued_work_across_unlocks() {
        let recent = Recent::default();
        let queued = recent.epoch();
        recent.generation.fetch_add(1, Ordering::SeqCst);
        assert_ne!(queued, recent.epoch());
        recent.record("wa-a", "queued", Source::Page, "pending", None);
        recent.cancel_pending("wa-a", "queued", "event");
        let record = &recent.records()[0];
        assert_eq!(record.status, "suppressed");
        assert_eq!(record.reason.as_deref(), Some("locked"));
    }
    #[test]
    fn page_id_sanitizer_allows_only_bounded_handle_chars() {
        assert_eq!(sanitize_page_id(Some("p-1")).as_deref(), Some("p-1"));
        assert_eq!(sanitize_page_id(Some("p-42")).as_deref(), Some("p-42"));
        assert_eq!(sanitize_page_id(None), None);
        assert_eq!(sanitize_page_id(Some("")), None);
        assert_eq!(sanitize_page_id(Some(&"a".repeat(33))), None);
        assert_eq!(sanitize_page_id(Some("p-1\";alert(1)")), None);
        assert_eq!(sanitize_page_id(Some("p 1")), None);
    }
    #[test]
    fn notify_when_locked_allows_private_alerts_and_scrubs_content() {
        let mut s = crate::settings::Settings::default();
        assert_eq!(
            suppression(&s, false, false, false, Source::Page, None),
            Some("locked")
        );
        s.notify_when_locked = true;
        assert_eq!(
            suppression(&s, false, false, false, Source::Page, None),
            None
        );
        let (title, body, icon) = delivery_content(
            false,
            "Alice".into(),
            "Secret OTP 123456".into(),
            Some(std::path::PathBuf::from("avatar.png")),
        );
        assert_eq!(title, "Zeph");
        assert!(!body.contains("Secret"));
        assert!(!body.contains("Alice"));
        assert!(icon.is_none());

        assert!(delivery_still_allowed(true, false, true));
        assert!(!delivery_still_allowed(false, false, true));
        assert!(!delivery_still_allowed(false, false, false));
        assert!(delivery_still_allowed(false, true, true));
        assert!(!delivery_still_allowed(false, true, false));
    }
    #[test]
    fn unlock_does_not_wipe_unread_real_notifications_on_next_message() {
        let recent = Recent::default();
        let initial_epoch = recent.epoch();

        // Unlocking still advances the epoch to cancel stale locked-state work,
        // but schedules only locked-placeholder cleanup rather than a full clear.
        let unlock_gen = recent.begin_unlock();
        assert_ne!(unlock_gen, initial_epoch);
        assert_eq!(recent.epoch(), unlock_gen);
        assert_eq!(
            recent.take_history_clear(unlock_gen),
            HistoryClear::LockedGroupOnly
        );

        // Next real messages arriving after unlock must not trigger any clear.
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::None);
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::None);

        // Locked-screen placeholders stay isolated from real message notifications.
        assert_eq!(toast_group(true), LOCKED_TOAST_GROUP);
        assert_eq!(toast_group(false), MESSAGES_TOAST_GROUP);
        assert_ne!(toast_group(true), toast_group(false));
    }
    #[test]
    fn lock_clears_all_once_and_subsequent_unlock_clears_only_locked_group() {
        let recent = Recent::default();

        // Locking requests a full Action Center wipe to hide unlocked previews.
        let lock_gen = recent.begin_lock();
        assert_eq!(recent.take_history_clear(lock_gen), HistoryClear::All);
        // A locked placeholder delivered afterward does not clear again.
        assert_eq!(recent.take_history_clear(lock_gen), HistoryClear::None);

        // Unlocking clears only the locked placeholder group; even if a real
        // message races ahead of on_unlock's background task, it never wipes
        // unread real notifications.
        let unlock_gen = recent.begin_unlock();
        assert_eq!(
            recent.take_history_clear(unlock_gen),
            HistoryClear::LockedGroupOnly
        );
        // Delayed unlock cleanup and subsequent messages become no-ops.
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::None);
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::None);
    }
    #[test]
    fn delayed_lock_clear_runs_before_next_unlocked_delivery_not_after() {
        let recent = Recent::default();
        let lock_gen = recent.begin_lock();
        let unlock_gen = recent.begin_unlock();

        // If a message after unlock runs before on_lock's blocking task, it
        // drains the pending lock wipe before showing itself so the delayed
        // lock/unlock tasks cannot later wipe the newly delivered alert.
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::All);
        assert_eq!(recent.take_history_clear(lock_gen), HistoryClear::None);
        assert_eq!(recent.take_history_clear(unlock_gen), HistoryClear::None);
    }
}
