use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// Per-account unread counts, keyed by account id. Managed app state.
pub type UnreadMap = Mutex<HashMap<String, u32>>;
/// Window label of the last-focused account window (e.g. `wa-default`). Managed app state.
pub type ActiveAccount = Mutex<String>;
/// Held across each account command's load-modify-save (and its window build),
/// so two account commands running at once can't interleave and lose a change.
static MUTATIONS: Mutex<()> = Mutex::new(());

pub fn lock_mutations() -> std::sync::MutexGuard<'static, ()> {
    MUTATIONS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A single WhatsApp account.
///
/// `store_uuid` is `Some` only for non-default accounts (used on macOS >= 14 as the
/// `WKWebsiteDataStore` identifier). It is persisted so the identifier is stable
/// across launches. The `default` account keeps `None` so it uses the default
/// webview store (preserving the pre-multi-account login).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Account {
    pub id: String,
    pub name: String,
    pub order: u32,
    #[serde(default)]
    pub store_uuid: Option<[u8; 16]>,
    /// Per-account switch for OS notifications and WhatsApp's alert tones.
    /// On by default; files written before it existed read as on.
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Colour picked for this account, an index into the six account colours.
    /// `None` until one is picked or the account list changes: it then follows
    /// the account's place in the order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<u8>,
    /// Marked as a work account: it notifies in Work mode and stays quiet in
    /// Personal mode.
    #[serde(default)]
    pub work: bool,
}

/// One-click preset for notifications, the privacy blur and the lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The user's own settings, untouched.
    #[default]
    Normal,
    /// No notification or alert tone from any account. Unread counts still show.
    Focus,
    /// Only work accounts notify; the blur goes on and hiding the window locks.
    Work,
    /// Work accounts stay quiet; the blur goes off.
    Personal,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::Normal, Mode::Focus, Mode::Work, Mode::Personal];

    pub fn parse(s: &str) -> Option<Mode> {
        Mode::ALL.into_iter().find(|m| m.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Mode::Normal => "normal",
            Mode::Focus => "focus",
            Mode::Work => "work",
            Mode::Personal => "personal",
        }
    }

    /// Name in the source language; pass it through `tr`.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Normal => "Normal",
            Mode::Focus => "Foco",
            Mode::Work => "Trabalho",
            Mode::Personal => "Pessoal",
        }
    }

    /// The privacy blur this mode asks for, or `None` to leave it as it is.
    pub fn blur(self) -> Option<bool> {
        match self {
            Mode::Work => Some(true),
            Mode::Personal => Some(false),
            _ => None,
        }
    }

    /// Work mode locks the app when its window is hidden (with the lock set up).
    pub fn locks_on_hide(self) -> bool {
        self == Mode::Work
    }
}

/// A mode name this build does not know reads as Normal, so an older Zeph never
/// throws the whole accounts file away over it.
impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Ok(Mode::parse(&s).unwrap_or_default())
    }
}

/// Whether `a` may notify and play alert tones in `mode`.
pub fn may_notify(mode: Mode, a: &Account) -> bool {
    a.notifications
        && match mode {
            Mode::Normal => true,
            Mode::Focus => false,
            Mode::Work => a.work,
            Mode::Personal => !a.work,
        }
}

fn default_true() -> bool {
    true
}

/// The persisted accounts file. `next_seq` is a monotonic counter so a removed-then
/// re-added account never reuses a stale id (and thus never collides with a stale
/// profile directory).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AccountsFile {
    pub accounts: Vec<Account>,
    pub next_seq: u32,
    /// Preferred startup account; independent of the historical `default` profile id.
    pub startup_account: Option<String>,
    /// The mode picked in the account bar or the tray.
    pub mode: Mode,
}

impl Default for AccountsFile {
    fn default() -> Self {
        Self {
            accounts: vec![Account {
                id: "default".to_string(),
                name: "WhatsApp".to_string(),
                order: 0,
                store_uuid: None,
                notifications: true,
                color: None,
                work: false,
            }],
            next_seq: 1,
            startup_account: None,
            mode: Mode::Normal,
        }
    }
}

// ---------------------------------------------------------------------------
// Pure mutations (no I/O) — unit-tested.
// ---------------------------------------------------------------------------

/// Append a new account. Allocates `acct-{next_seq}`, bumps `next_seq`, places it
/// after the current highest `order`, and gives it a fresh persisted store UUID.
pub fn add(f: &mut AccountsFile, name: &str) -> Account {
    fix_colours(f);
    let id = format!("acct-{}", f.next_seq);
    f.next_seq += 1;
    let order = f
        .accounts
        .iter()
        .map(|a| a.order)
        .max()
        .map_or(0, |m| m + 1);
    let acct = Account {
        id,
        name: name.to_string(),
        order,
        store_uuid: Some(gen_store_uuid()),
        notifications: true,
        color: Some(least_used_colour(f)),
        work: false,
    };
    f.accounts.push(acct.clone());
    acct
}

/// Remove an account by id. Refuses to remove the last remaining account, and
/// errors if the id is unknown. Returns the removed account on success.
pub fn remove(f: &mut AccountsFile, id: &str) -> Result<Account, String> {
    if f.accounts.len() <= 1 {
        return Err(tr("Não é possível remover a última conta.").into());
    }
    let Some(pos) = f.accounts.iter().position(|a| a.id == id) else {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    };
    fix_colours(f);
    let removed = f.accounts.remove(pos);
    if f.startup_account.as_deref() == Some(id) {
        f.startup_account = None;
    }
    Ok(removed)
}

/// Older files and a removed preference fall back to the first account in UI order.
pub fn startup_account(f: &AccountsFile) -> Option<&Account> {
    f.startup_account
        .as_deref()
        .and_then(|id| f.accounts.iter().find(|a| a.id == id))
        .or_else(|| f.accounts.iter().min_by_key(|a| a.order))
}

pub fn set_startup_account(f: &mut AccountsFile, id: &str) -> Result<(), String> {
    if !f.accounts.iter().any(|a| a.id == id) {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    }
    f.startup_account = Some(id.to_owned());
    Ok(())
}

/// Rename an account by id. Errors if the id is unknown.
pub fn rename(f: &mut AccountsFile, id: &str, name: &str) -> Result<(), String> {
    let Some(acct) = f.accounts.iter_mut().find(|a| a.id == id) else {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    };
    acct.name = name.to_string();
    Ok(())
}

/// Turn one account's notifications on or off. Errors if the id is unknown.
pub fn set_notifications(f: &mut AccountsFile, id: &str, on: bool) -> Result<(), String> {
    let Some(acct) = f.accounts.iter_mut().find(|a| a.id == id) else {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    };
    acct.notifications = on;
    Ok(())
}

/// Number of account colours: green, blue, amber, purple, teal and red, in the
/// order of [`TITLE_MARKERS`] and the window border palette.
pub const COLOURS: u8 = 6;

/// Pick a colour for one account, or `None` to follow its place in the order.
pub fn set_colour(f: &mut AccountsFile, id: &str, color: Option<u8>) -> Result<(), String> {
    if color.is_some_and(|c| c >= COLOURS) {
        return Err("Cor inválida.".into());
    }
    if !f.accounts.iter().any(|a| a.id == id) {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    }
    fix_colours(f);
    if let Some(acct) = f.accounts.iter_mut().find(|a| a.id == id) {
        acct.color = color;
    }
    Ok(())
}

/// The colour `id` shows: the picked one, else its place in the order.
pub fn colour_of(f: &AccountsFile, id: &str) -> Option<u8> {
    let mut ordered: Vec<&Account> = f.accounts.iter().collect();
    ordered.sort_by_key(|a| a.order);
    let pos = ordered.iter().position(|a| a.id == id)?;
    Some(ordered[pos].color.unwrap_or(pos as u8 % COLOURS) % COLOURS)
}

/// Freeze every account's shown colour, so adding or moving accounts never
/// changes the colour of the others.
fn fix_colours(f: &mut AccountsFile) {
    let shown: Vec<Option<u8>> = f.accounts.iter().map(|a| colour_of(f, &a.id)).collect();
    for (acct, c) in f.accounts.iter_mut().zip(shown) {
        acct.color = c;
    }
}

/// The colour the fewest accounts show, the first one on a tie.
fn least_used_colour(f: &AccountsFile) -> u8 {
    let mut count = [0usize; COLOURS as usize];
    for a in &f.accounts {
        if let Some(c) = colour_of(f, &a.id) {
            count[c as usize] += 1;
        }
    }
    (0..COLOURS).min_by_key(|&c| count[c as usize]).unwrap_or(0)
}

/// Whether the account behind a window label may notify, given its own switch
/// and the mode. Unknown accounts count as on outside Focus, so a stale label
/// never swallows a message.
pub fn notifications_on(f: &AccountsFile, label: &str) -> bool {
    match id_from_label(label).and_then(|id| f.accounts.iter().find(|a| a.id == id)) {
        Some(a) => may_notify(f.mode, a),
        None => f.mode != Mode::Focus,
    }
}

/// Mark one account as a work account, or not. Errors if the id is unknown.
pub fn set_work(f: &mut AccountsFile, id: &str, on: bool) -> Result<(), String> {
    let Some(acct) = f.accounts.iter_mut().find(|a| a.id == id) else {
        return Err(trf("Conta não encontrada: {0}", &[&id]));
    };
    acct.work = on;
    Ok(())
}

/// Exact permutation only: no omitted or repeated accounts.
pub fn reorder(f: &mut AccountsFile, ids: &[String]) -> Result<(), String> {
    let unique: std::collections::HashSet<_> = ids.iter().collect();
    if ids.len() != f.accounts.len()
        || unique.len() != ids.len()
        || ids.iter().any(|id| !f.accounts.iter().any(|a| &a.id == id))
    {
        return Err(tr("A ordem deve conter todas as contas uma única vez").into());
    }
    fix_colours(f);
    for a in &mut f.accounts {
        a.order = ids.iter().position(|id| id == &a.id).unwrap() as u32;
    }
    Ok(())
}

/// Sum of unread across all accounts.
pub fn aggregate_unread(map: &HashMap<String, u32>) -> u32 {
    map.values().copied().sum()
}

// ---------------------------------------------------------------------------
// Label / path helpers.
// ---------------------------------------------------------------------------

/// Window label for an account (e.g. `wa-default`).
pub fn window_label(id: &str) -> String {
    format!("wa-{id}")
}

/// Extract the account id from a window label, or `None` if not an account label.
pub fn id_from_label(label: &str) -> Option<&str> {
    label.strip_prefix("wa-")
}

/// The on-disk profile directory for an account (Linux/Windows data_directory).
#[cfg(not(target_os = "macos"))]
pub fn profile_dir(app: &AppHandle, id: &str) -> tauri::Result<PathBuf> {
    Ok(app.path().app_data_dir()?.join("profiles").join(id))
}

/// Whether a Windows account still uses a legacy per-account `data_directory`
/// (`profiles/<id>`). Keeping legacy folders in place avoids invalidating DPAPI
/// keys and logging existing sessions out.
#[cfg(windows)]
pub fn has_legacy_profile_dir(app: &AppHandle, id: &str) -> bool {
    profile_dir(app, id).is_ok_and(|dir| dir.exists())
}

/// Delete an account's browsing data store. Removes any legacy `profiles/<id>`
/// folder on Linux/Windows and, on Windows/macOS, deletes the named profile
/// associated with `store_uuid`.
pub async fn delete_profile(app: &AppHandle, id: &str, store_uuid: Option<[u8; 16]>) {
    #[cfg(not(target_os = "macos"))]
    if let Ok(dir) = profile_dir(app, id) {
        if dir.exists() {
            // WebView2 can still hold files for a moment after its window is
            // destroyed, so retry briefly instead of leaving an orphaned profile.
            for attempt in 0..5 {
                if std::fs::remove_dir_all(&dir).is_ok() || !dir.exists() {
                    break;
                }
                if attempt < 4 {
                    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                }
            }
        }
    }
    #[cfg(any(windows, target_os = "macos"))]
    if let Some(uuid) = store_uuid {
        for attempt in 0..5 {
            match app.remove_profile(uuid).await {
                Ok(()) => break,
                Err(e) => {
                    if attempt < 4 {
                        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
                    } else {
                        crate::dlog::log(&format!("accounts: failed to remove profile: {e}"));
                    }
                }
            }
        }
    }
    #[cfg(target_os = "linux")]
    let _ = store_uuid;
    #[cfg(target_os = "macos")]
    let _ = id;
}

// ---------------------------------------------------------------------------
// Persistence (mirrors settings.rs).
// ---------------------------------------------------------------------------

fn accounts_path(app: &AppHandle) -> tauri::Result<PathBuf> {
    let dir = app.path().app_config_dir()?;
    std::fs::create_dir_all(&dir)?;
    Ok(dir.join("accounts.json"))
}

pub fn load(app: &AppHandle) -> AccountsFile {
    use crate::jsonfile::Loaded;
    let Ok(path) = accounts_path(app) else {
        return AccountsFile::default();
    };
    match crate::jsonfile::read::<AccountsFile>(&path) {
        Loaded::Ok(f) | Loaded::Recovered(f) => {
            let (file, backfilled) = ensure_account(f);
            if backfilled {
                let _ = save(app, &file);
            }
            file
        }
        Loaded::Missing => AccountsFile::default(),
        Loaded::Corrupt => {
            // Defaults will overwrite this on the next save; keep a copy so the
            // account list (and its profile ids) can be restored by hand.
            crate::jsonfile::preserve_corrupt(&path);
            AccountsFile::default()
        }
    }
}

/// An empty configuration still needs one profile to display WhatsApp's login.
/// Non-default accounts also need a persisted `store_uuid` for shared-environment
/// WebView2/WKWebView named profiles. Returns `(file, backfilled_uuid)`.
fn ensure_account(mut file: AccountsFile) -> (AccountsFile, bool) {
    if file.accounts.is_empty() {
        file.accounts = AccountsFile::default().accounts;
        file.startup_account = None;
        file.next_seq = file.next_seq.max(1);
    }
    let mut backfilled = false;
    for acct in &mut file.accounts {
        if acct.id != "default" && acct.store_uuid.is_none() {
            acct.store_uuid = Some(gen_store_uuid());
            backfilled = true;
        }
    }
    (file, backfilled)
}

#[cfg(test)]
mod empty_account_tests {
    use super::*;
    #[test]
    fn empty_configuration_opens_first_login_profile() {
        let (file, backfilled) = ensure_account(AccountsFile {
            accounts: vec![],
            next_seq: 7,
            startup_account: Some("gone".into()),
            mode: Mode::Normal,
        });
        assert!(!backfilled);
        assert_eq!(file.accounts.len(), 1);
        assert_eq!(startup_account(&file).unwrap().id, "default");
        assert_eq!(file.accounts[0].store_uuid, None);
        assert_eq!(file.next_seq, 7);
        assert_eq!(file.startup_account, None);
    }

    #[test]
    fn ensure_account_backfills_store_uuid_for_non_default_accounts() {
        let (file, backfilled) = ensure_account(AccountsFile {
            accounts: vec![
                Account {
                    id: "default".into(),
                    name: "Main".into(),
                    order: 0,
                    store_uuid: None,
                    notifications: true,
                    color: None,
                    work: false,
                },
                Account {
                    id: "acct-1".into(),
                    name: "Work".into(),
                    order: 1,
                    store_uuid: None,
                    notifications: true,
                    color: None,
                    work: false,
                },
            ],
            next_seq: 2,
            startup_account: None,
            mode: Mode::Normal,
        });
        assert!(backfilled);
        assert_eq!(file.accounts[0].store_uuid, None);
        assert!(file.accounts[1].store_uuid.is_some());
        assert_ne!(file.accounts[1].store_uuid, Some([0; 16]));
    }
}

pub fn save(app: &AppHandle, f: &AccountsFile) -> tauri::Result<()> {
    let path = accounts_path(app)?;
    crate::jsonfile::save(&path, f)?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Store UUID generation (Windows/macOS profile_identifier).
// ---------------------------------------------------------------------------

/// Generate a non-nil RFC-4122 v4-shaped 16-byte identifier.
///
/// macOS's `WKWebsiteDataStore.dataStoreForIdentifier:` raises
/// `NSInvalidArgumentException` on the all-zeros UUID and wry does not guard it,
/// so this must never return `[0; 16]`. We use the current `SystemTime` nanos
/// XORed with a process-local monotonic counter — NOT `DefaultHasher`, which is
/// both nil-prone and hash-unstable across Rust versions.
pub fn gen_store_uuid() -> [u8; 16] {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0);

    let hi = nanos.rotate_left(17) ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let lo = counter
        .rotate_left(31)
        .wrapping_add(nanos.wrapping_mul(0xD6E8_FEB8_6659_FD93));

    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&hi.to_le_bytes());
    b[8..].copy_from_slice(&lo.to_le_bytes());

    // RFC-4122 v4 bits.
    b[6] = (b[6] & 0x0F) | 0x40;
    b[8] = (b[8] & 0x3F) | 0x80;

    // The version/variant bits above already guarantee non-nil (b[6] >= 0x40),
    // but guard explicitly in case this is ever refactored.
    if b == [0u8; 16] {
        b[0] = 1;
    }
    debug_assert!(b != [0u8; 16]);
    b
}

const TITLE_MARKERS: [&str; 6] = ["🟢 ", "🔵 ", "🟠 ", "🟣 ", "🩵 ", "🔴 "];

/// Leading account marker for multi-account window titles, matching the
/// 6-colour palette order in [`crate::accent`]. Single-account windows keep an
/// unprefixed title.
pub fn title_prefix(position: Option<usize>, count: usize) -> &'static str {
    if count <= 1 {
        return "";
    }
    match position {
        Some(pos) => TITLE_MARKERS[pos % TITLE_MARKERS.len()],
        None => "",
    }
}

/// Colour marker prefix for `id` within `file`, ordered by `Account::order`.
pub fn account_title_prefix(file: &AccountsFile, id: &str) -> &'static str {
    let colour = colour_of(file, id).map(usize::from);
    title_prefix(colour, file.accounts.len())
}

/// The marker for a real window's title. None on Windows, whose title bar draws
/// emoji without colour: there the colour is on the icon (see [`crate::appicon`]).
pub fn window_title_prefix(file: &AccountsFile, id: &str) -> &'static str {
    if cfg!(windows) {
        ""
    } else {
        account_title_prefix(file, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifications_default_on_and_old_files_read_as_on() {
        let f = AccountsFile::default();
        assert!(notifications_on(&f, "wa-default"));
        let old: AccountsFile = serde_json::from_str(
            r#"{"accounts":[{"id":"default","name":"WhatsApp","order":0}],"next_seq":1}"#,
        )
        .unwrap();
        assert!(old.accounts[0].notifications);
    }

    #[test]
    fn notifications_switch_is_per_account_and_roundtrips() {
        let mut f = AccountsFile::default();
        let other = add(&mut f, "Work");
        set_notifications(&mut f, &other.id, false).unwrap();
        assert!(notifications_on(&f, "wa-default"));
        assert!(!notifications_on(&f, &window_label(&other.id)));
        assert!(notifications_on(&f, "wa-unknown"));
        assert!(set_notifications(&mut f, "nope", false).is_err());
        let back: AccountsFile = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back, f);
    }

    #[test]
    fn reorder_requires_an_exact_permutation_without_changing_profiles() {
        let mut f = AccountsFile::default();
        let other = add(&mut f, "B");
        let before = f.clone();
        assert!(reorder(&mut f, &["default".into(), "default".into()]).is_err());
        assert_eq!(f, before);
        reorder(&mut f, &[other.id.clone(), "default".into()]).unwrap();
        assert_eq!(startup_account(&f).unwrap().id, other.id);
        assert_eq!(f.accounts[1].store_uuid, before.accounts[1].store_uuid);
    }

    #[test]
    fn startup_preference_survives_roundtrip_without_changing_profile_identity() {
        let mut f = AccountsFile::default();
        let second = add(&mut f, "Work");
        set_startup_account(&mut f, &second.id).unwrap();
        let restored: AccountsFile =
            serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(startup_account(&restored), Some(&second));
        assert_eq!(restored.accounts[0].id, "default");
        assert_eq!(restored.accounts[0].store_uuid, None);
    }

    #[test]
    fn missing_or_stale_startup_preference_uses_ui_order() {
        let mut f = AccountsFile::default();
        add(&mut f, "Work");
        f.accounts.reverse();
        assert_eq!(startup_account(&f).unwrap().id, "default");
        f.startup_account = Some("removed-id".into());
        assert_eq!(startup_account(&f).unwrap().id, "default");
    }

    #[test]
    fn removing_preferred_account_selects_remaining_account() {
        let mut f = AccountsFile::default();
        let second = add(&mut f, "Work");
        set_startup_account(&mut f, &second.id).unwrap();
        remove(&mut f, &second.id).unwrap();
        assert_eq!(startup_account(&f).unwrap().id, "default");
        assert_eq!(f.startup_account, None);
    }

    #[test]
    fn startup_selection_rejects_unknown_id_without_mutating_state() {
        let mut f = AccountsFile::default();
        let before = f.clone();
        assert!(set_startup_account(&mut f, "missing").is_err());
        assert_eq!(f, before);
    }

    #[test]
    fn no_startup_account_when_list_is_empty() {
        let mut f = AccountsFile::default();
        f.accounts.clear();
        assert!(startup_account(&f).is_none());
    }

    #[test]
    fn default_file_has_single_default_account() {
        let f = AccountsFile::default();
        assert_eq!(f.accounts.len(), 1);
        let a = &f.accounts[0];
        assert_eq!(a.id, "default");
        assert_eq!(a.name, "WhatsApp");
        assert_eq!(a.order, 0);
        assert_eq!(a.store_uuid, None);
        assert_eq!(f.next_seq, 1);
    }

    #[test]
    fn add_increments_seq_and_order() {
        let mut f = AccountsFile::default();
        let a = add(&mut f, "Work");
        assert_eq!(a.id, "acct-1");
        assert_eq!(a.name, "Work");
        assert_eq!(a.order, 1);
        assert_eq!(f.next_seq, 2);

        let b = add(&mut f, "Personal");
        assert_eq!(b.id, "acct-2");
        assert_eq!(b.order, 2);
        assert_eq!(f.next_seq, 3);
        assert_eq!(f.accounts.len(), 3);
    }

    #[test]
    fn added_account_has_non_nil_store_uuid() {
        let mut f = AccountsFile::default();
        let a = add(&mut f, "Work");
        let uuid = a.store_uuid.expect("non-default account has a store_uuid");
        assert_ne!(uuid, [0u8; 16]);
    }

    #[test]
    fn gen_store_uuid_is_non_nil_and_v4_shaped() {
        let b = gen_store_uuid();
        assert_ne!(b, [0u8; 16]);
        assert_eq!(b[6] & 0xF0, 0x40, "version nibble must be 4");
        assert_eq!(b[8] & 0xC0, 0x80, "variant bits must be 10xxxxxx");
    }

    #[test]
    fn gen_store_uuid_differs_across_calls() {
        let a = gen_store_uuid();
        let b = gen_store_uuid();
        assert_ne!(a, b);
    }

    #[test]
    fn remove_works_and_preserves_others() {
        let mut f = AccountsFile::default();
        let a = add(&mut f, "Work");
        let _b = add(&mut f, "Personal");
        let removed = remove(&mut f, &a.id).unwrap();
        assert_eq!(removed.id, a.id);
        assert_eq!(f.accounts.len(), 2);
        assert!(f.accounts.iter().any(|x| x.id == "default"));
        assert!(f.accounts.iter().any(|x| x.id == "acct-2"));
        assert!(!f.accounts.iter().any(|x| x.id == "acct-1"));
    }

    #[test]
    fn cannot_remove_last_account() {
        let mut f = AccountsFile::default();
        let err = remove(&mut f, "default").unwrap_err();
        assert!(err.contains("última conta"));
        assert_eq!(f.accounts.len(), 1);
    }

    #[test]
    fn remove_unknown_id_is_err() {
        let mut f = AccountsFile::default();
        add(&mut f, "Work");
        let err = remove(&mut f, "nope").unwrap_err();
        assert!(err.contains("Conta não encontrada"));
        assert_eq!(f.accounts.len(), 2);
    }

    #[test]
    fn rename_updates_name() {
        let mut f = AccountsFile::default();
        rename(&mut f, "default", "Primary").unwrap();
        assert_eq!(f.accounts[0].name, "Primary");
    }

    #[test]
    fn rename_unknown_id_is_err() {
        let mut f = AccountsFile::default();
        let err = rename(&mut f, "nope", "x").unwrap_err();
        assert!(err.contains("Conta não encontrada"));
    }

    #[test]
    fn json_roundtrip() {
        let mut f = AccountsFile::default();
        add(&mut f, "Work");
        add(&mut f, "Personal");
        let json = serde_json::to_string(&f).unwrap();
        let back: AccountsFile = serde_json::from_str(&json).unwrap();
        assert_eq!(f, back);
    }

    #[test]
    fn partial_json_fills_defaults() {
        // Account without store_uuid (serde default = None) inside a custom file.
        let f: AccountsFile = serde_json::from_str(
            r#"{"accounts":[{"id":"default","name":"WhatsApp","order":0}],"next_seq":5}"#,
        )
        .unwrap();
        assert_eq!(f.accounts.len(), 1);
        assert_eq!(f.accounts[0].store_uuid, None);
        assert_eq!(f.next_seq, 5);
    }

    #[test]
    fn empty_json_gives_default() {
        let f: AccountsFile = serde_json::from_str("{}").unwrap();
        assert_eq!(f, AccountsFile::default());
    }

    #[test]
    fn default_account_store_uuid_is_none_after_roundtrip() {
        let f = AccountsFile::default();
        let json = serde_json::to_string(&f).unwrap();
        let back: AccountsFile = serde_json::from_str(&json).unwrap();
        assert_eq!(back.accounts[0].store_uuid, None);
    }

    #[test]
    fn window_label_format() {
        assert_eq!(window_label("default"), "wa-default");
        assert_eq!(window_label("acct-2"), "wa-acct-2");
    }

    #[test]
    fn id_from_label_round_trips() {
        assert_eq!(id_from_label("wa-default"), Some("default"));
        assert_eq!(id_from_label("wa-acct-2"), Some("acct-2"));
        assert_eq!(id_from_label("settings"), None);
        for id in ["default", "acct-7"] {
            assert_eq!(id_from_label(&window_label(id)), Some(id));
        }
    }

    #[test]
    fn aggregate_unread_sums_all() {
        let mut m = HashMap::new();
        m.insert("default".to_string(), 3);
        m.insert("acct-1".to_string(), 4);
        m.insert("acct-2".to_string(), 0);
        assert_eq!(aggregate_unread(&m), 7);
    }

    #[test]
    fn aggregate_unread_zero_when_all_clear() {
        let mut m = HashMap::new();
        m.insert("default".to_string(), 0);
        m.insert("acct-1".to_string(), 0);
        assert_eq!(aggregate_unread(&m), 0);
        assert_eq!(aggregate_unread(&HashMap::new()), 0);
    }

    #[test]
    fn title_prefix_is_empty_for_single_or_unknown_account() {
        assert_eq!(title_prefix(Some(0), 1), "");
        assert_eq!(title_prefix(Some(0), 0), "");
        assert_eq!(title_prefix(None, 2), "");

        let f = AccountsFile::default();
        assert_eq!(account_title_prefix(&f, "default"), "");
        assert_eq!(account_title_prefix(&f, "missing"), "");
    }

    #[test]
    fn window_titles_have_no_marker_on_windows_only() {
        let mut f = AccountsFile::default();
        add(&mut f, "Work");
        let marker = if cfg!(windows) { "" } else { "🟢 " };
        assert_eq!(window_title_prefix(&f, "default"), marker);
    }

    #[test]
    fn title_prefix_follows_account_order_and_wraps() {
        let mut f = AccountsFile::default();
        for n in 1..=6 {
            add(&mut f, &format!("Acct {n}"));
        }
        assert_eq!(account_title_prefix(&f, "default"), "🟢 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[1].id), "🔵 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[2].id), "🟠 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[3].id), "🟣 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[4].id), "🩵 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[5].id), "🔴 ");
        assert_eq!(account_title_prefix(&f, &f.accounts[6].id), "🟢 ");
        assert_eq!(account_title_prefix(&f, "unknown"), "");

        // The colour stays with the account when the order changes.
        let mut reordered = f.clone();
        reordered.accounts.truncate(2);
        reordered.accounts[0].order = 10;
        reordered.accounts[1].order = 2;
        assert_eq!(
            account_title_prefix(&reordered, &reordered.accounts[1].id),
            "🔵 "
        );
        assert_eq!(
            account_title_prefix(&reordered, &reordered.accounts[0].id),
            "🟢 "
        );
    }

    #[test]
    fn modes_decide_which_accounts_notify() {
        let mut f = AccountsFile::default();
        let work = add(&mut f, "Kantor");
        set_work(&mut f, &work.id, true).unwrap();
        let home = window_label("default");
        let office = window_label(&work.id);
        let both = |f: &AccountsFile| (notifications_on(f, &home), notifications_on(f, &office));
        assert_eq!(both(&f), (true, true));
        f.mode = Mode::Focus;
        assert_eq!(both(&f), (false, false));
        assert!(!notifications_on(&f, "wa-unknown"));
        f.mode = Mode::Work;
        assert_eq!(both(&f), (false, true));
        f.mode = Mode::Personal;
        assert_eq!(both(&f), (true, false));
        // The account's own switch still wins.
        set_notifications(&mut f, "default", false).unwrap();
        assert_eq!(both(&f), (false, false));
        assert!(set_work(&mut f, "missing", true).is_err());
    }

    #[test]
    fn mode_is_saved_and_unknown_names_read_as_normal() {
        let mut f = AccountsFile::default();
        f.mode = Mode::Work;
        let json = serde_json::to_string(&f).unwrap();
        assert!(json.contains(r#""mode":"work""#));
        assert_eq!(
            serde_json::from_str::<AccountsFile>(&json).unwrap().mode,
            Mode::Work
        );
        let odd: AccountsFile = serde_json::from_str(
            r#"{"accounts":[{"id":"default","name":"A","order":0}],"next_seq":1,"mode":"vacation"}"#,
        )
        .unwrap();
        assert_eq!(odd.mode, Mode::Normal);
        assert_eq!(odd.accounts.len(), 1);
        for m in Mode::ALL {
            assert_eq!(Mode::parse(m.as_str()), Some(m));
        }
        assert_eq!(Mode::Work.blur(), Some(true));
        assert_eq!(Mode::Personal.blur(), Some(false));
        assert_eq!(Mode::Focus.blur(), None);
        assert!(Mode::Work.locks_on_hide() && !Mode::Personal.locks_on_hide());
    }

    #[test]
    fn old_files_follow_the_order_until_the_list_changes() {
        let mut f: AccountsFile = serde_json::from_str(
            r#"{"accounts":[{"id":"default","name":"A","order":0},{"id":"acct-1","name":"B","order":1}],"next_seq":2}"#,
        )
        .unwrap();
        assert_eq!(colour_of(&f, "default"), Some(0));
        assert_eq!(colour_of(&f, "acct-1"), Some(1));
        assert!(!serde_json::to_string(&f).unwrap().contains("color"));
        reorder(&mut f, &["acct-1".to_string(), "default".to_string()]).unwrap();
        assert_eq!(colour_of(&f, "default"), Some(0));
        assert_eq!(colour_of(&f, "acct-1"), Some(1));
    }

    #[test]
    fn a_picked_colour_sticks_and_new_accounts_take_a_free_one() {
        let mut f = AccountsFile::default();
        let b = add(&mut f, "B");
        assert_eq!(colour_of(&f, &b.id), Some(1));
        set_colour(&mut f, "default", Some(2)).unwrap();
        let c = add(&mut f, "C");
        assert_eq!(colour_of(&f, &c.id), Some(0));
        assert_eq!(colour_of(&f, "default"), Some(2));
        set_colour(&mut f, &b.id, Some(2)).unwrap();
        assert_eq!(account_title_prefix(&f, &b.id), "🟠 ");
        assert!(set_colour(&mut f, &b.id, Some(COLOURS)).is_err());
        assert!(set_colour(&mut f, "missing", Some(0)).is_err());
        assert_eq!(colour_of(&f, "missing"), None);
    }
}
