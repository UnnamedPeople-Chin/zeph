//! Browser extensions on WhatsApp's pages. Experimental, Windows only: WebView2
//! can load Chrome extensions, WKWebView and WebKitGTK cannot.
//!
//! An extension reads every chat and can act as the user, so nothing is loaded
//! until the user switches this on and picks a folder. Zeph keeps its own copy of
//! that folder: what was agreed to does not change when the original does.
//!
//! Only account profiles load extensions. Zeph's own pages (settings, the bar,
//! the lock screen with its password) use the `management` profile, where they
//! stay off: a pattern such as `<all_urls>` would match those pages too.
//!
//! WebView2 fixes the switch per profile folder when its browser starts, so every
//! change here waits for a restart.

use crate::i18n::{tr, trf};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use tauri::{AppHandle, Manager, Webview};

/// The window with an extension's own settings page.
pub const OPTIONS_LABEL: &str = "extension-options";
const MAX_BYTES: u64 = 100 << 20;
const MAX_FILES: usize = 10_000;
const MAX_JSON: u64 = 2 << 20;
const MAX_ICON: u64 = 256 << 10;
/// Reaches programs outside the browser, other pages of it, or its connection
/// (Zeph's own proxy setting must hold).
const REFUSED: [&str; 3] = ["nativeMessaging", "debugger", "proxy"];

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    /// Folder name of Zeph's copy. WebView2 derives an extension's id, and with it
    /// the place of its saved data, from the path, so an update keeps the folder.
    pub slot: String,
    pub name: String,
    pub version: String,
    /// Counts replacements, also those that keep the version.
    rev: u32,
    /// The id WebView2 gave it, once it was loaded.
    id: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    enabled: bool,
    items: Vec<Item>,
    /// Every id Zeph ever loaded. A profile keeps its extensions, so a removed one
    /// has to be taken out of each profile the next time that profile opens.
    known_ids: Vec<String>,
}

impl Store {
    /// What a start with this configuration loads.
    fn effective(&self) -> Vec<(&str, u32)> {
        let on = self.enabled;
        let mut v: Vec<_> = self.items.iter().filter(|_| on).collect();
        v.sort_by(|a, b| a.slot.cmp(&b.slot));
        v.into_iter().map(|i| (i.slot.as_str(), i.rev)).collect()
    }
}

/// The configuration this run started with.
static START: OnceLock<Store> = OnceLock::new();
/// Extensions WebView2 refused in this run.
static FAILED: Mutex<Vec<String>> = Mutex::new(Vec::new());
static WRITE: Mutex<()> = Mutex::new(());

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn root(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    Ok(dir.join("extensions"))
}

fn load(app: &AppHandle) -> Store {
    use crate::jsonfile::{read, Loaded};
    let Ok(path) = root(app).map(|d| d.join("extensions.json")) else {
        return Store::default();
    };
    match read::<Store>(&path) {
        Loaded::Ok(s) | Loaded::Recovered(s) => s,
        // Unreadable: nothing loads until the user switches it on again.
        Loaded::Missing | Loaded::Corrupt => Store::default(),
    }
}

fn update<T>(app: &AppHandle, change: impl FnOnce(&mut Store) -> T) -> Result<T, String> {
    let _w = guard(&WRITE);
    let mut store = load(app);
    let out = change(&mut store);
    let dir = root(app)?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::jsonfile::save(&dir.join("extensions.json"), &store).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Remember what this run starts with. Before the first account view: every view
/// of a profile must be created with the same answer from [`active`].
pub fn init(app: &AppHandle) {
    if !cfg!(windows) {
        return;
    }
    let store = load(app);
    if let Ok(root) = root(app) {
        sweep(&root, &store.items);
    }
    let _ = START.set(store);
}

/// Delete copies that are not in the list, such as one that was still in use when
/// it was removed. A profile would load it as long as its files exist, and nothing
/// would show that it runs.
fn sweep(root: &Path, items: &[Item]) {
    for entry in std::fs::read_dir(root).into_iter().flatten().flatten() {
        let listed = items.iter().any(|i| entry.file_name() == i.slot.as_str());
        if !listed && entry.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

/// Whether account views load extensions in this run.
#[cfg(windows)]
pub fn active() -> bool {
    START.get().is_some_and(|s| !s.effective().is_empty())
}

// ---------------------------------------------------------------------------
// The folder the user picks.
// ---------------------------------------------------------------------------

fn read_json(path: &Path) -> Option<Value> {
    if std::fs::metadata(path).ok()?.len() > MAX_JSON {
        return None;
    }
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

/// Does a match pattern cover WhatsApp Web?
fn reaches_whatsapp(pattern: &str) -> bool {
    const HOST: &str = "web.whatsapp.com";
    if pattern == "<all_urls>" {
        return true;
    }
    let Some((scheme, rest)) = pattern.split_once("://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    let host = host.split(':').next().unwrap_or("");
    matches!(scheme, "*" | "https")
        && (host == "*"
            || host == HOST
            || host.strip_prefix("*.").is_some_and(|domain| {
                HOST == domain || HOST.strip_suffix(domain).is_some_and(|h| h.ends_with('.'))
            }))
}

fn strings(v: &Value) -> impl Iterator<Item = &str> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str)
}

struct Manifest {
    /// What makes two folders the same extension.
    identity: String,
    name: String,
    version: String,
}

/// Check a manifest. `message` looks up a `__MSG_key__` text of the extension.
fn check(m: &Value, message: impl Fn(&str) -> Option<String>) -> Result<Manifest, String> {
    let missing = || tr("Esta pasta não tem uma extensão do Chrome (manifest.json).").into_owned();
    let raw = m["name"].as_str().ok_or_else(missing)?;
    let version = m["version"].as_str().ok_or_else(missing)?;
    if m["manifest_version"].as_u64() != Some(3) {
        return Err(
            tr("Esta extensão usa um formato antigo que o navegador não aceita mais.").into_owned(),
        );
    }
    let asked = strings(&m["permissions"]).chain(strings(&m["optional_permissions"]));
    let refused: Vec<_> = asked.filter(|p| REFUSED.contains(p)).collect();
    if !refused.is_empty() {
        return Err(trf(
            "Esta extensão pede um acesso que o Zeph não permite: {0}.",
            &[&refused.join(", ")],
        ));
    }
    let scripts = m["content_scripts"].as_array().into_iter().flatten();
    if !scripts
        .flat_map(|s| strings(&s["matches"]))
        .chain(strings(&m["host_permissions"]))
        .any(reaches_whatsapp)
    {
        return Err(tr("Esta extensão não funciona no WhatsApp Web.").into_owned());
    }
    let name = raw
        .strip_prefix("__MSG_")
        .and_then(|k| k.strip_suffix("__"))
        .and_then(message)
        .unwrap_or_else(|| raw.to_string());
    let clean = |s: &str, max: usize| -> String {
        let s: String = s.chars().filter(|c| !c.is_control()).take(max).collect();
        s.trim().to_string()
    };
    let name = clean(&name, 80);
    if name.is_empty() {
        return Err(missing());
    }
    Ok(Manifest {
        identity: m["key"].as_str().unwrap_or(&name).to_string(),
        version: clean(version, 30),
        name,
    })
}

fn inspect(dir: &Path) -> Result<Manifest, String> {
    let manifest = read_json(&dir.join("manifest.json")).unwrap_or(Value::Null);
    let locale = manifest["default_locale"].as_str().unwrap_or("en");
    // A plain folder name, never a path out of the extension.
    let locale = Some(locale).filter(|l| l.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
    let messages = locale
        .and_then(|l| read_json(&dir.join("_locales").join(l).join("messages.json")))
        .unwrap_or(Value::Null);
    check(&manifest, |key| {
        let entry = messages
            .as_object()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))?;
        entry.1["message"].as_str().map(str::to_string)
    })
}

/// The picked folder, or the only extension folder inside it: unpacking a ZIP
/// often leaves one more level.
fn find_extension(picked: &Path) -> PathBuf {
    if picked.join("manifest.json").is_file() {
        return picked.to_path_buf();
    }
    let mut inside = std::fs::read_dir(picked)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("manifest.json").is_file());
    match (inside.next(), inside.next()) {
        (Some(only), None) => only,
        _ => picked.to_path_buf(),
    }
}

/// Copy the files, without links and without Chrome's own `_metadata`: at the top,
/// names that start with "_" are refused in an unpacked extension, except
/// `_locales`. Further down they are ordinary files that bundlers do write.
fn copy_files(top: &Path, to: &Path) -> Result<(), String> {
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut todo = vec![(top.to_path_buf(), to.to_path_buf())];
    while let Some((from, to)) = todo.pop() {
        std::fs::create_dir_all(&to).map_err(|e| e.to_string())?;
        for entry in std::fs::read_dir(&from).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            let (kind, name) = (
                entry.file_type().map_err(|e| e.to_string())?,
                entry.file_name(),
            );
            if from == top && name.to_string_lossy().starts_with('_') && name != "_locales" {
                continue;
            }
            files += 1;
            if kind.is_dir() {
                todo.push((entry.path(), to.join(name)));
            } else if kind.is_file() {
                bytes += entry.metadata().map_err(|e| e.to_string())?.len();
                if bytes <= MAX_BYTES {
                    std::fs::copy(entry.path(), to.join(name)).map_err(|e| e.to_string())?;
                }
            }
            if bytes > MAX_BYTES || files > MAX_FILES {
                return Err(tr("A extensão é grande demais.").into_owned());
            }
        }
    }
    Ok(())
}

/// A virus scanner or the running browser can hold a file for a moment.
fn patiently(mut action: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    for _ in 0..5 {
        if action().is_ok() {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
    action()
}

/// Put `new` in the place of `dest`, or leave `dest` as it was.
fn replace_dir(new: &Path, dest: &Path) -> std::io::Result<()> {
    let old = dest.with_extension("old");
    if old.exists() {
        patiently(|| std::fs::remove_dir_all(&old))?;
    }
    if dest.exists() {
        patiently(|| std::fs::rename(dest, &old))?;
    }
    if let Err(e) = patiently(|| std::fs::rename(new, dest)) {
        let _ = std::fs::rename(&old, dest);
        return Err(e);
    }
    let _ = std::fs::remove_dir_all(&old);
    Ok(())
}

/// Check and copy an extension folder. Returns its slot, name and version.
fn install(root: &Path, picked: &Path) -> Result<Item, String> {
    use sha2::{Digest, Sha256};
    let from = find_extension(picked);
    let found = inspect(&from)?;
    let digest = Sha256::digest(found.identity.as_bytes());
    let slot: String = digest[..8].iter().map(|b| format!("{b:02x}")).collect();
    let staging = root.join(format!("{slot}.new"));
    let _ = std::fs::remove_dir_all(&staging);
    let copied = copy_files(&from, &staging)
        // The copy is what will run, so the copy is what must pass.
        .and_then(|()| inspect(&staging))
        .and_then(|copy| {
            if copy.identity != found.identity {
                return Err("changed while copying".into());
            }
            replace_dir(&staging, &root.join(&slot)).map_err(|e| e.to_string())?;
            Ok(copy)
        });
    if copied.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    let copy = copied?;
    Ok(Item {
        slot,
        name: copy.name,
        version: copy.version,
        ..Item::default()
    })
}

fn add(app: &AppHandle, picked: &Path) -> Result<Item, String> {
    let new = install(&root(app)?, picked)?;
    let item = update(app, |s| {
        match s.items.iter_mut().find(|i| i.slot == new.slot) {
            Some(i) => {
                (i.name, i.version) = (new.name, new.version);
                i.rev += 1;
                i.clone()
            }
            None => {
                // Not 0 again after a removal in the same run: the files changed.
                let rev = START
                    .get()
                    .and_then(|s| s.items.iter().find(|i| i.slot == new.slot))
                    .map_or(0, |i| i.rev + 1);
                s.items.push(Item { rev, ..new });
                s.items.last().cloned().unwrap_or_default()
            }
        }
    })?;
    crate::dlog::log("extensions: folder added");
    Ok(item)
}

// ---------------------------------------------------------------------------
// WebView2.
// ---------------------------------------------------------------------------

/// Bring a profile in line with the list, right after its view was created. Runs
/// on the UI thread, where WebView2 also answers.
#[cfg(windows)]
pub fn sync(app: &AppHandle, view: &tauri::webview::PlatformWebview) {
    if let Err(e) = webview2::sync(app, view, true) {
        crate::dlog::log(&format!("extensions: not available: {e}"));
        let start = START.get().map(|s| s.items.clone()).unwrap_or_default();
        guard(&FAILED).extend(start.into_iter().map(|i| i.slot));
    }
}

/// Take a removed extension and what it saved out of the accounts that are open.
/// Their pages are left alone: a reload could end a call.
// ponytail: an account that sleeps keeps the saved data until an extension is used
// again; the extension itself cannot run, its files are gone.
#[cfg(windows)]
fn forget(app: &AppHandle) {
    let views = app.webviews().into_iter().filter(|_| active());
    for (_, view) in views.filter(|(label, _)| label.starts_with("wa-")) {
        let handle = app.clone();
        let _ = view.with_webview(move |v| {
            if let Err(e) = webview2::sync(&handle, &v, false) {
                crate::dlog::log(&format!("extensions: not taken out: {e}"));
            }
        });
    }
}

#[cfg(windows)]
mod webview2 {
    use super::*;
    use std::{cell::Cell, rc::Rc};
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2BrowserExtension, ICoreWebView2Profile7, ICoreWebView2_13,
    };
    use webview2_com::{
        take_pwstr, BrowserExtensionRemoveCompletedHandler, NavigationCompletedEventHandler,
        ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler,
    };
    use windows::core::{w, Interface, Result, HSTRING, PWSTR};

    /// Shows the page again after the last change: it may have started without an
    /// extension, or with one that is gone now.
    #[derive(Clone)]
    struct Changes {
        left: Rc<Cell<usize>>,
        page: ICoreWebView2,
        reload: bool,
    }
    impl Changes {
        fn one_done(&self) -> Result<()> {
            self.left.set(self.left.get().saturating_sub(1));
            if self.left.get() > 0 || !self.reload {
                return Ok(());
            }
            // SAFETY: the page's own UI thread, like everything here.
            unsafe {
                let mut url = PWSTR::null();
                self.page.Source(&mut url)?;
                // Still on its way: it will start with the right extensions, and a
                // reload now would show the blank page before it instead.
                if !take_pwstr(url).starts_with("https:") {
                    return Ok(());
                }
                self.page.Reload()
            }
        }
    }

    pub fn sync(
        app: &AppHandle,
        view: &tauri::webview::PlatformWebview,
        reload: bool,
    ) -> Result<()> {
        let app = app.clone();
        // SAFETY: the UI thread that owns the controller; its handlers run there too.
        unsafe {
            let page = view.controller().CoreWebView2()?;
            let profile = page
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile7>()?;
            let same = profile.clone();
            let listed = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(
                move |result, list| {
                    result?;
                    let mut found = vec![];
                    if let Some(list) = list {
                        let mut count = 0;
                        list.Count(&mut count)?;
                        for i in 0..count {
                            let extension = list.GetValueAtIndex(i)?;
                            found.push((id_of(&extension)?, extension));
                        }
                    }
                    apply(&app, &page, &same, found, reload)
                },
            ));
            profile.GetBrowserExtensions(&listed)
        }
    }

    unsafe fn id_of(extension: &ICoreWebView2BrowserExtension) -> Result<String> {
        let mut id = PWSTR::null();
        extension.Id(&mut id)?;
        Ok(take_pwstr(id))
    }

    unsafe fn apply(
        app: &AppHandle,
        page: &ICoreWebView2,
        profile: &ICoreWebView2Profile7,
        found: Vec<(String, ICoreWebView2BrowserExtension)>,
        reload: bool,
    ) -> Result<()> {
        let store = load(app);
        let started = |slot: &str| {
            let start = START.get();
            start.is_some_and(|s| s.items.iter().any(|i| i.slot == slot))
        };
        // Neither what was removed since the start nor what was added since.
        let wanted: Vec<_> = store.items.iter().filter(|i| started(&i.slot)).collect();
        // Replaced or switched off since the start: it waits for the restart.
        let as_started = |w: &Item| {
            let start = START.get().into_iter().flat_map(|s| &s.items);
            start
                .into_iter()
                .any(|i| i.slot == w.slot && i.rev == w.rev)
        };
        let has = |id: &Option<String>| found.iter().any(|(f, _)| Some(f) == id.as_ref());
        let missing: Vec<Item> = wanted
            .iter()
            .filter(|w| reload && store.enabled && as_started(w) && !has(&w.id))
            .copied()
            .cloned()
            .collect();
        // Edge has extensions of its own in every profile: only Zeph's are taken out.
        let extra: Vec<_> = found
            .iter()
            .filter(|(id, _)| store.known_ids.contains(id))
            .filter(|(id, _)| !wanted.iter().any(|w| w.id.as_ref() == Some(id)))
            .collect();
        let changes = Changes {
            left: Rc::new(Cell::new(missing.len() + extra.len())),
            page: page.clone(),
            reload,
        };
        for (_, extension) in extra {
            let changes = changes.clone();
            let removed = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |r| {
                let said = if r.is_ok() { "removed" } else { "NOT removed" };
                crate::dlog::log(&format!("extensions: {said} from a profile"));
                changes.one_done()
            }));
            extension.Remove(&removed)?;
        }
        let Ok(root) = root(app) else { return Ok(()) };
        if !missing.is_empty() {
            open_if_left_blank(page)?;
        }
        for item in missing {
            let path = HSTRING::from(root.join(&item.slot).as_path());
            let (app, changes) = (app.clone(), changes.clone());
            let added = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(
                move |result, extension| {
                    let id = match (result, extension) {
                        (Ok(()), Some(extension)) => id_of(&extension),
                        (Err(e), _) => Err(e),
                        _ => Err(windows::core::Error::empty()),
                    };
                    match id {
                        Ok(id) => {
                            let saved = remember(&app, &item.slot, id);
                            crate::dlog::log(&format!(
                                "extensions: loaded into a profile, saved={}",
                                saved.is_ok()
                            ));
                        }
                        Err(e) => {
                            crate::dlog::log(&format!("extensions: refused: {e}"));
                            guard(&FAILED).push(item.slot.clone());
                        }
                    }
                    changes.one_done()
                },
            ));
            profile.AddBrowserExtension(&path, &added)?;
        }
        Ok(())
    }

    /// Some extensions reload WhatsApp when they are added. While it is still on its
    /// way that reloads the blank page before it, and WhatsApp never comes.
    unsafe fn open_if_left_blank(page: &ICoreWebView2) -> Result<()> {
        let tries = Cell::new(0);
        let done = NavigationCompletedEventHandler::create(Box::new(move |page, _| {
            let Some(page) = page else { return Ok(()) };
            let mut url = PWSTR::null();
            page.Source(&mut url)?;
            if take_pwstr(url) != "about:blank" || tries.get() >= 5 {
                return Ok(());
            }
            tries.set(tries.get() + 1);
            crate::dlog::log("extensions: WhatsApp opened again after a blank page");
            page.Navigate(w!("https://web.whatsapp.com/"))
        }));
        page.add_NavigationCompleted(&done, &mut 0)
    }

    fn remember(app: &AppHandle, slot: &str, id: String) -> std::result::Result<(), String> {
        update(app, |s| {
            if !s.known_ids.contains(&id) {
                s.known_ids.push(id.clone());
            }
            if let Some(i) = s.items.iter_mut().find(|i| i.slot == slot) {
                i.id = Some(id);
            }
        })
    }
}

// ---------------------------------------------------------------------------
// Settings → System → Extensions.
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct Row {
    slot: String,
    name: String,
    version: String,
    /// "on", "restart" (starts with the next launch), "failed" or "off".
    state: &'static str,
    /// It has a page of its own that can be opened now.
    options: bool,
    /// A `data:` URL.
    icon: Option<String>,
}

#[derive(Serialize)]
pub struct Overview {
    supported: bool,
    enabled: bool,
    /// Something changed that a restart will apply.
    restart: bool,
    items: Vec<Row>,
}

fn row_state(now: &Store, start: &Store, item: &Item, failed: bool) -> &'static str {
    let running = start.enabled
        && start
            .items
            .iter()
            .any(|i| i.slot == item.slot && i.rev == item.rev);
    match (now.enabled, running, failed) {
        (false, ..) => "off",
        (true, true, true) => "failed",
        (true, true, false) => "on",
        (true, false, _) => "restart",
    }
}

fn options_page(root: &Path, item: &Item) -> Option<tauri::Url> {
    let manifest = read_json(&root.join(&item.slot).join("manifest.json"))?;
    let page = manifest["options_ui"]["page"]
        .as_str()
        .or_else(|| manifest["options_page"].as_str())
        // Last, because it often asks which tab is active, and here that is itself.
        .or_else(|| manifest["action"]["default_popup"].as_str())?;
    let id = item.id.as_ref()?;
    let base: tauri::Url = format!("chrome-extension://{id}/").parse().ok()?;
    let url = base.join(page).ok()?;
    own_page(&url, id).then_some(url)
}

/// The extension's own picture, the largest up to 128 pixels.
fn icon(root: &Path, item: &Item) -> Option<String> {
    let dir = root.join(&item.slot);
    let manifest = read_json(&dir.join("manifest.json"))?;
    let sizes = manifest["icons"].as_object()?.iter();
    let (_, path) = sizes
        .filter_map(|(size, path)| Some((size.parse::<u32>().ok()?, path.as_str()?)))
        .filter(|(size, _)| *size <= 128)
        .max_by_key(|(size, _)| *size)?;
    // A file of the extension, never one outside its folder.
    let path = Path::new(path.trim_start_matches('/'));
    if !path
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let file = dir.join(path);
    if std::fs::metadata(&file).ok()?.len() > MAX_ICON {
        return None;
    }
    let bytes = std::fs::read(file).ok()?;
    crate::appicon::png_size(&bytes)?;
    let data = crate::accountphoto::base64(&bytes);
    Some(format!("data:image/png;base64,{data}"))
}

fn own_page(url: &tauri::Url, id: &str) -> bool {
    url.scheme() == "chrome-extension" && url.host_str() == Some(id)
}

fn overview(app: &AppHandle) -> Result<Overview, String> {
    let (now, root) = (load(app), root(app)?);
    let start = START.get().cloned().unwrap_or_default();
    let failed = guard(&FAILED).clone();
    let items = now.items.iter().map(|i| {
        let state = row_state(&now, &start, i, failed.contains(&i.slot));
        Row {
            slot: i.slot.clone(),
            name: i.name.clone(),
            version: i.version.clone(),
            state,
            options: state == "on" && options_page(&root, i).is_some(),
            icon: icon(&root, i),
        }
    });
    Ok(Overview {
        supported: cfg!(windows),
        enabled: now.enabled,
        restart: now.effective() != start.effective(),
        items: items.collect(),
    })
}

/// The account bar has a button for them.
pub fn in_bar(app: &AppHandle) -> bool {
    cfg!(windows) && load(app).enabled
}

#[tauri::command]
pub fn extensions_overview(window: Webview, app: AppHandle) -> Result<Overview, String> {
    crate::integration::local(&window, &app)?;
    overview(&app)
}

#[tauri::command(async)]
pub fn set_extensions_enabled(
    window: Webview,
    app: AppHandle,
    enabled: bool,
) -> Result<Overview, String> {
    crate::integration::local(&window, &app)?;
    if !cfg!(windows) {
        return Err("unsupported".into());
    }
    update(&app, |s| s.enabled = enabled)?;
    crate::dlog::log(&format!("extensions: switched on={enabled}"));
    crate::integration::broadcast(&app);
    overview(&app)
}

/// Ask for an extension's folder and keep a copy. `None` when cancelled, else the
/// name and version that were added.
#[tauri::command]
pub async fn add_extension(
    window: Webview,
    app: AppHandle,
) -> Result<Option<(String, String)>, String> {
    crate::integration::local(&window, &app)?;
    if !cfg!(windows) || !load(&app).enabled {
        return Err("unsupported".into());
    }
    use tauri_plugin_dialog::DialogExt;
    let dialog = app.dialog().file().set_title(tr("Pasta da extensão"));
    let Some(picked) = dialog.set_parent(&window.window()).blocking_pick_folder() else {
        return Ok(None);
    };
    // Zeph may have locked, or the switch gone off, while the picker was open.
    crate::lock::require_unlocked(&app)?;
    if !load(&app).enabled {
        return Err("unsupported".into());
    }
    let picked = picked.into_path().map_err(|e| e.to_string())?;
    let item = add(&app, &picked)?;
    Ok(Some((item.name, item.version)))
}

#[tauri::command(async)]
pub fn remove_extension(window: Webview, app: AppHandle, slot: String) -> Result<Overview, String> {
    crate::integration::local(&window, &app)?;
    let found = update(&app, |s| {
        let before = s.items.len();
        s.items.retain(|i| i.slot != slot);
        s.items.len() != before
    })?;
    // `slot` comes from the page: only a folder that was in the list is deleted.
    if found {
        close_options(&app);
        #[cfg(windows)]
        forget(&app);
        let dir = root(&app)?.join(&slot);
        let _ = patiently(|| std::fs::remove_dir_all(&dir));
        crate::dlog::log("extensions: folder removed");
    }
    overview(&app)
}

#[cfg(windows)]
struct Environment(webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Environment);
// SAFETY: only carried. It comes from the UI thread and the window that uses it is
// created there; Tauri moves the same object the same way for pop-up windows.
#[cfg(windows)]
unsafe impl Send for Environment {}

/// Close the options window and wait until it is gone: it keeps the profile of its
/// account in use, and its label is needed for the next one.
pub fn close_options(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OPTIONS_LABEL) {
        let _ = window.destroy();
        let _ = patiently(|| match app.get_webview_window(OPTIONS_LABEL) {
            Some(_) => Err(std::io::ErrorKind::ResourceBusy.into()),
            None => Ok(()),
        });
    }
}

/// Open an extension's own settings page. They are kept per account, so this is
/// the page of the account on screen.
#[tauri::command]
pub async fn open_extension_options(
    window: Webview,
    app: AppHandle,
    slot: String,
) -> Result<(), String> {
    crate::integration::local(&window, &app)?;
    #[cfg(not(windows))]
    {
        let _ = slot;
        Err("unsupported".into())
    }
    #[cfg(windows)]
    {
        let store = load(&app);
        let item = store.items.iter().find(|i| i.slot == slot);
        let start = START.get().cloned().unwrap_or_default();
        let failed = guard(&FAILED).clone();
        let item = item
            .filter(|i| row_state(&store, &start, i, failed.contains(&i.slot)) == "on")
            .ok_or("unknown extension")?;
        let url = options_page(&root(&app)?, item).ok_or("no options page")?;
        // The account in the window that shows Settings, or the menu's button.
        let label = crate::sessions::selected(&app, &crate::mode_menu::opener(&app, &window));
        let closed = || tr("Conta não está aberta").into_owned();
        let label = label.ok_or_else(closed)?;
        let view = app.get_webview(&label).ok_or_else(closed)?;
        // The same browser as that account, whatever it was started with: a second
        // one on its profile is refused as soon as one option differs, such as a
        // proxy that waits for a restart.
        let (tx, rx) = std::sync::mpsc::channel();
        view.with_webview(move |v| {
            let _ = tx.send(Environment(v.environment()));
        })
        .map_err(|e| e.to_string())?;
        let environment = rx.recv_timeout(std::time::Duration::from_secs(5));
        let environment = environment.map_err(|e| e.to_string())?.0;
        let accounts = crate::accounts::load(&app).accounts;
        let account = crate::accounts::id_from_label(&label)
            .and_then(|id| accounts.iter().find(|a| a.id == id))
            .ok_or_else(closed)?;
        close_options(&app);
        let id = item.id.clone().unwrap_or_default();
        let (nav_app, tab_app) = (app.clone(), app.clone());
        let builder =
            tauri::WebviewWindowBuilder::new(&app, OPTIONS_LABEL, tauri::WebviewUrl::External(url))
                .title(format!("{} — {}", item.name, account.name))
                .inner_size(760.0, 680.0)
                .min_inner_size(420.0, 360.0)
                .center()
                .with_environment(environment)
                .on_navigation(move |url| {
                    let own = own_page(url, &id);
                    if !own {
                        crate::opener::open_url(&nav_app, url.clone());
                    }
                    own
                })
                .on_new_window(move |url, _| {
                    crate::opener::open_url(&tab_app, url);
                    tauri::webview::NewWindowResponse::Deny
                })
                .on_download(|_, _| false);
        let icon = crate::appicon::current(&app);
        let win = builder
            .icon(icon.big.clone())
            .and_then(|b| b.build())
            .map_err(|e| e.to_string())?;
        crate::appicon::set_taskbar_icon(&win.as_ref().window(), &icon);
        // Zeph may have locked while the window was being made.
        crate::lock::require_unlocked(&app).inspect_err(|_| close_options(&app))
    }
}

/// The hidden test's second run starts with an extension that asks for every
/// page. The first run starts without any.
#[cfg(all(windows, debug_assertions))]
pub fn seed_smoke(app: &AppHandle) -> Result<(), String> {
    let on = std::env::var_os("ZEPH_SMOKE_EXTENSION").map(PathBuf::from);
    if let Some(dir) = &on {
        add(app, dir)?;
    }
    update(app, |s| s.enabled = on.is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zeph-ext-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
    fn manifest(change: Value) -> Value {
        let mut m = json!({"manifest_version":3,"name":"Probe","version":"1.0",
            "content_scripts":[{"matches":["https://web.whatsapp.com/*"],"js":["a.js"]}]});
        for (k, v) in change.as_object().unwrap() {
            m[k] = v.clone();
        }
        m
    }
    fn write(dir: &Path, m: &Value) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join("manifest.json"), format!("\u{feff}{m}")).unwrap();
        std::fs::write(dir.join("a.js"), m["version"].to_string()).unwrap();
    }

    #[test]
    fn patterns_that_cover_whatsapp_web() {
        for yes in [
            "<all_urls>",
            "*://*/*",
            "https://*/*",
            "https://web.whatsapp.com/*",
            "*://*.whatsapp.com/*",
            "https://*.web.whatsapp.com/*",
            "https://*.com/*",
            "https://web.whatsapp.com:443/*",
        ] {
            assert!(reaches_whatsapp(yes), "{yes}");
        }
        for no in [
            "",
            "https://x.com/*",
            "http://*/*",
            "https://*.app.com/*",
            "https://*.notwhatsapp.com/*",
            "https://web.whatsapp.com.evil.example/*",
            "file:///*",
        ] {
            assert!(!reaches_whatsapp(no), "{no}");
        }
    }

    #[test]
    fn a_manifest_is_refused_with_a_reason() {
        let none = |_: &str| None;
        let ok = |change| check(&manifest(change), none).is_ok();
        assert!(ok(json!({})));
        assert!(ok(
            json!({"content_scripts":[],"host_permissions":["*://*/*"]})
        ));
        assert!(!ok(json!({"manifest_version":2})));
        assert!(!ok(json!({"name":" \u{7} "})));
        assert!(!ok(json!({"version":3})));
        assert!(!ok(
            json!({"content_scripts":[{"matches":["https://x.com/*"]}]})
        ));
        for p in REFUSED {
            assert!(!ok(json!({"permissions":["storage",p]})), "{p}");
            assert!(!ok(json!({"optional_permissions":[p]})), "optional {p}");
        }
        assert!(check(&Value::Null, none).is_err());
        let named = check(&manifest(json!({"name":"__MSG_appName__"})), |k| {
            (k == "appName").then(|| "My\n Extension".into())
        });
        assert_eq!(named.unwrap().name, "My Extension");
    }

    #[test]
    fn installing_copies_updates_in_place_and_leaves_nothing_behind() {
        let (root, src) = (folder("root"), folder("src"));
        // One level down, as a ZIP leaves it, with Chrome's own folder beside it.
        let inner = src.join("probe-main");
        write(&inner, &manifest(json!({})));
        for (dir, file) in [
            ("_metadata", "hashes.json"),
            ("_locales/en", "messages.json"),
            ("assets", "_helpers.js"),
        ] {
            std::fs::create_dir_all(inner.join(dir)).unwrap();
            std::fs::write(inner.join(dir).join(file), "{}").unwrap();
        }
        let first = install(&root, &src).unwrap();
        let copy = root.join(&first.slot);
        assert_eq!((&*first.name, &*first.version), ("Probe", "1.0"));
        assert!(copy.join("_locales/en/messages.json").is_file());
        assert!(copy.join("assets/_helpers.js").is_file());
        assert!(!copy.join("_metadata").exists());

        write(&inner, &manifest(json!({"version":"2.0"})));
        let second = install(&root, &inner).unwrap();
        assert_eq!((&second.slot, &*second.version), (&first.slot, "2.0"));
        assert_eq!(
            std::fs::read_to_string(copy.join("a.js")).unwrap(),
            "\"2.0\""
        );

        // A refused folder does not touch what is installed.
        write(&inner, &manifest(json!({"permissions":["debugger"]})));
        assert!(install(&root, &inner).is_err());
        assert_eq!(
            std::fs::read_to_string(copy.join("a.js")).unwrap(),
            "\"2.0\""
        );
        let left: Vec<_> = std::fs::read_dir(&root).unwrap().flatten().collect();
        assert_eq!(left.len(), 1, "{left:?}");

        // At the next start: what is not listed goes, what is listed stays.
        std::fs::write(root.join("extensions.json"), "{}").unwrap();
        std::fs::create_dir_all(root.join("leftover.new")).unwrap();
        sweep(&root, &[second]);
        assert!(copy.join("a.js").is_file() && !root.join("leftover.new").exists());
        sweep(&root, &[]);
        assert!(!copy.exists() && root.join("extensions.json").is_file());
        for d in [root, src] {
            std::fs::remove_dir_all(d).unwrap();
        }
    }

    #[test]
    fn rows_and_the_restart_hint_follow_what_is_running() {
        let item = |slot: &str, rev| Item {
            slot: slot.into(),
            rev,
            ..Item::default()
        };
        let store = |enabled, items: &[Item]| Store {
            enabled,
            items: items.to_vec(),
            ..Store::default()
        };
        let (a, a2, b) = (item("a", 0), item("a", 1), item("b", 0));
        let start = store(true, &[a.clone(), b.clone()]);
        assert_eq!(row_state(&start, &start, &a, false), "on");
        assert_eq!(row_state(&start, &start, &a, true), "failed");
        assert_eq!(row_state(&start, &start, &a2, false), "restart");
        assert_eq!(row_state(&store(false, &[]), &start, &a, false), "off");
        assert_eq!(row_state(&start, &Store::default(), &a, false), "restart");
        // Order and an empty list make no difference; a replacement does.
        assert_eq!(store(true, &[b.clone(), a]).effective(), start.effective());
        assert_ne!(store(true, &[a2, b]).effective(), start.effective());
        assert_eq!(store(true, &[]).effective(), store(false, &[]).effective());
    }

    #[test]
    fn an_options_page_stays_inside_its_extension() {
        let root = folder("options");
        let item = Item {
            slot: "s".into(),
            id: Some("abcdefghijklmnopabcdefghijklmnop".into()),
            ..Item::default()
        };
        let page = |page: &str| {
            write(
                &root.join("s"),
                &manifest(json!({"options_ui":{"page":page}})),
            );
            options_page(&root, &item).map(|u| u.to_string())
        };
        let own = "chrome-extension://abcdefghijklmnopabcdefghijklmnop/";
        assert_eq!(page("options/o.html"), Some(format!("{own}options/o.html")));
        assert_eq!(page("../../x.html"), Some(format!("{own}x.html")));
        for out in [
            "https://x.com/",
            "//other/x.html",
            "javascript:alert(1)",
            "file:///c:/",
        ] {
            assert_eq!(page(out), None, "{out}");
        }
        std::fs::remove_dir_all(root).unwrap();
    }
}
