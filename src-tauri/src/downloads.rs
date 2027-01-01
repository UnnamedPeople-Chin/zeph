//! Download feedback (issue #21): when a download finishes, the WhatsApp window
//! shows a small toast with the file name and **Open** / **Show in folder**
//! buttons — the browser pattern — or says that the download failed.
//!
//! The page never learns where a file was saved. Each finished download gets a
//! session-local id; the toast's buttons send that id back (`open_download` /
//! `reveal_download`), and only paths recorded here can be opened. A file type
//! that runs code when opened (installers, scripts, executables) is never
//! opened, only shown in its folder: the page could press "Open" by itself, and a
//! file someone sent in a chat must not be one call away from running.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Default)]
pub struct Downloads(Mutex<Inner>);

#[derive(Default)]
struct Inner {
    next_id: u64,
    next_seq: u64,
    finished: HashMap<u64, PathBuf>,
    /// Destination chosen at request time, by URL, paired with insertion order.
    /// macOS reports no path when a download finishes, so the toast needs the one we picked.
    requested: HashMap<String, (u64, PathBuf)>,
    /// Windows staged destination by URL (issue #151), paired with insertion order:
    /// avoids relying solely on engine-reported path string matching when a download finishes.
    #[cfg(any(windows, test))]
    staged: HashMap<String, (u64, PathBuf)>,
    /// Last folder the user saved or extracted a file into during this session.
    last_save_dir: Option<PathBuf>,
}

/// How many finished downloads stay openable from their toast.
const KEEP: usize = 200;

fn insert_bounded(
    map: &mut HashMap<String, (u64, PathBuf)>,
    next_seq: &mut u64,
    url: &str,
    destination: &Path,
) {
    if !map.contains_key(url) && map.len() >= KEEP {
        if let Some(oldest) = map
            .iter()
            .min_by_key(|(_, (seq, _))| *seq)
            .map(|(k, _)| k.clone())
        {
            map.remove(&oldest);
        }
    }
    *next_seq += 1;
    let seq = *next_seq;
    map.insert(url.to_string(), (seq, destination.to_path_buf()));
}

impl Downloads {
    #[cfg(any(not(windows), test))]
    pub fn requested(&self, url: &str, destination: &Path) {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Inner {
            next_seq,
            requested,
            ..
        } = &mut *inner;
        insert_bounded(requested, next_seq, url, destination);
    }

    #[cfg(any(windows, test))]
    pub fn requested_staged(&self, url: &str, destination: &Path) {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Inner {
            next_seq,
            requested,
            staged,
            ..
        } = &mut *inner;
        insert_bounded(requested, next_seq, url, destination);
        insert_bounded(staged, next_seq, url, destination);
    }

    /// Resolve a staged Windows download when `Finished` fires: accepts either an
    /// engine-reported path inside [`staging_dir`] or the destination recorded by
    /// [`requested_staged`] for `url` (so short/long path or case differences from
    /// WebView2 never bypass the Save As dialog).
    #[cfg(any(windows, test))]
    pub fn take_staged(&self, url: &str, reported: Option<&Path>) -> Option<PathBuf> {
        let tracked = {
            let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
            inner.staged.remove(url).map(|(_, p)| p)
        };
        if let Some(p) = reported.filter(|p| is_staged(p)) {
            return Some(p.to_path_buf());
        }
        if let Some(tracked) = tracked {
            if let Some(p) = reported.filter(|p| p.exists()) {
                return Some(p.to_path_buf());
            }
            return Some(tracked);
        }
        None
    }

    /// Record a finished download and return its id. `path` is what the engine
    /// reported; without it, the destination chosen at request time is used.
    pub fn finished(&self, url: &str, path: Option<PathBuf>) -> Option<(u64, PathBuf)> {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let requested = inner.requested.remove(url).map(|(_, p)| p);
        let path = path.or(requested)?;
        let path = add_sniffed_extension(path);
        inner.next_id += 1;
        let id = inner.next_id;
        if inner.finished.len() >= KEEP {
            if let Some(oldest) = inner.finished.keys().min().copied() {
                inner.finished.remove(&oldest);
            }
        }
        inner.finished.insert(id, path.clone());
        Some((id, path))
    }

    /// Record a path directly without a pending request URL (used for extracted
    /// batch files or "Save As" from the preview window).
    pub fn record_finished(&self, path: PathBuf) -> u64 {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.next_id += 1;
        let id = inner.next_id;
        if inner.finished.len() >= KEEP {
            if let Some(oldest) = inner.finished.keys().min().copied() {
                inner.finished.remove(&oldest);
            }
        }
        inner.finished.insert(id, path);
        id
    }

    pub fn failed(&self, url: &str) {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.requested.remove(url);
        #[cfg(any(windows, test))]
        inner.staged.remove(url);
    }

    pub fn path(&self, id: u64) -> Option<PathBuf> {
        let inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.finished.get(&id).cloned()
    }

    /// Remember a folder the user picked for saving or extracting during this session.
    pub fn remember_save_folder(&self, dir: &Path) {
        if dir.is_dir() {
            let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
            inner.last_save_dir = Some(strip_verbatim(dir));
        }
    }

    /// Remember the parent folder of a file path the user chose to save to.
    pub fn remember_save_dir(&self, file_path: &Path) {
        if let Some(parent) = file_path.parent() {
            self.remember_save_folder(parent);
        }
    }

    /// Forget the session's last Save As folder (e.g. when the configured default changes).
    pub fn clear_last_save_dir(&self) {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.last_save_dir = None;
    }

    /// Choose the initial folder for a save or extract dialog: last folder used in
    /// this session (if it still exists), else the configured download folder, else
    /// `fallback` (the OS Downloads folder).
    pub fn preferred_save_dir(
        &self,
        configured: Option<&str>,
        fallback: Option<PathBuf>,
    ) -> Option<PathBuf> {
        let remembered = {
            let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
            match inner.last_save_dir.as_deref() {
                Some(dir) if dir.is_dir() => Some(dir.to_path_buf()),
                Some(_) => {
                    inner.last_save_dir = None;
                    None
                }
                None => None,
            }
        };
        remembered
            .or_else(|| configured_dir(configured))
            .or(fallback)
    }
}

/// Extensions that are opened directly. Anything else (programs, scripts,
/// macro-enabled Office files, HTML/SVG, shortcuts, disk images, unknown types)
/// is shown in its folder instead, where the user can still choose to run it.
/// An allowlist, so a type nobody thought of fails safe.
const SAFE_TO_OPEN: &[&str] = &[
    // documents
    "pdf", "txt", "md", "csv", "rtf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "odt", "ods",
    "odp", "vcf", // images
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "heic", "heif", "avif", "tif", "tiff",
    // audio
    "mp3", "m4a", "aac", "ogg", "oga", "opus", "wav", "flac", "amr", // video
    "mp4", "m4v", "mov", "mkv", "webm", "avi", "3gp", // archives
    "zip", "7z", "rar", "gz", "tar",
];

/// Whether "Open" must be replaced by "Show in folder" for this file.
pub fn is_risky(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return true;
    };
    let ext = ext.to_ascii_lowercase();
    !SAFE_TO_OPEN.contains(&ext.as_str())
}

/// Whether this file type has an in-app preview renderer.
pub fn is_previewable(path: &Path) -> bool {
    let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    crate::preview::classify_extension(ext) != crate::preview::FileKind::Unsupported
}

/// The page call that shows the toast. Only the file *name* goes to the page.
pub fn toast_js(done: Option<(u64, &Path)>) -> String {
    let payload = match done {
        Some((id, path)) => serde_json::json!({
            "ok": true,
            "id": id,
            "name": path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "download".into()),
            "canOpen": !is_risky(path),
            "canPreview": is_previewable(path),
        }),
        None => serde_json::json!({ "ok": false }),
    };
    format!("window.__zephDownloadDone&&window.__zephDownloadDone({payload});")
}

/// Toast after extracting a multi-file WhatsApp batch ZIP into a folder.
pub fn batch_toast_js(id: u64, count: usize, folder_name: &str) -> String {
    let payload = serde_json::json!({
        "ok": true,
        "id": id,
        "name": folder_name,
        "canOpen": false,
        "canPreview": false,
        "batchCount": count,
    });
    format!("window.__zephDownloadDone&&window.__zephDownloadDone({payload});")
}

/// Toast when a download finished staging but could not be saved to the
/// destination folder (e.g. Windows Controlled Folder Access or permission
/// error). Never reports false success.
#[cfg(any(windows, test))]
pub fn save_failed_toast_js() -> String {
    let payload = serde_json::json!({ "ok": false, "saveFailed": true });
    format!("window.__zephDownloadDone&&window.__zephDownloadDone({payload});")
}

/// Check a folder offered as the download destination: it must exist, be a
/// directory and accept a new file. The probe file is removed again.
pub fn validate_dir(dir: &Path) -> Result<(), String> {
    use crate::i18n::tr;
    if !dir.is_dir() {
        return Err(tr("A pasta não existe.").into_owned());
    }
    let probe = dir.join(format!(".zeph-write-test-{}", std::process::id()));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(())
        }
        Err(_) => Err(tr("Não é possível gravar nessa pasta.").into_owned()),
    }
}

/// The configured download folder if it is still usable. If it has vanished or
/// stopped being writable the caller falls back to the default Downloads
/// folder; that is logged (no path: dlog keeps personal data out).
pub fn configured_dir(configured: Option<&str>) -> Option<PathBuf> {
    let dir = PathBuf::from(configured?);
    match validate_dir(&dir) {
        Ok(()) => Some(dir),
        Err(_) => {
            crate::dlog::log(
                "download: custom folder unusable, using the default Downloads folder",
            );
            None
        }
    }
}

/// Move a destination chosen by the engine (which names files against the
/// default folder) into `dir`, keeping the file name and the engine's
/// `name (1).ext` scheme so nothing already there is overwritten.
#[cfg(any(not(windows), test))]
pub fn place_in(dir: &Path, destination: &mut PathBuf) {
    let full = destination
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "download".into());
    let (base, ext) = full
        .split_once('.')
        .map(|(b, e)| (b.to_string(), format!(".{e}")))
        .unwrap_or((full.clone(), String::new()));
    let mut candidate = dir.join(&full);
    let mut counter = 1;
    while candidate.exists() {
        candidate = dir.join(format!("{base} ({counter}){ext}"));
        counter += 1;
    }
    *destination = candidate;
}

/// Whether the name the engine picked is no name at all (issue #92): WebKitGTK
/// gives `blob:` downloads an empty suggested name, so wry ends up with the
/// download folder itself, or with `" (1)"` after its de-dup step replaced the
/// folder's own name one level up.
#[cfg(any(not(windows), test))]
fn is_unnamed(destination: &Path) -> bool {
    let Some(name) = destination.file_name().and_then(|n| n.to_str()) else {
        return true;
    };
    let t = name.trim();
    let counter_only = t
        .strip_prefix('(')
        .and_then(|r| r.strip_suffix(')'))
        .is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()));
    t.is_empty() || counter_only || destination.is_dir()
}

/// `yyyymmdd-hhmmss` (UTC) for a Unix time, for generated file names.
#[cfg(any(not(windows), test))]
pub fn timestamp_name(unix_secs: u64) -> String {
    let days = (unix_secs / 86_400) as i64;
    let rem = unix_secs % 86_400;
    // Civil-from-days (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}-{:02}{:02}{:02}",
        rem / 3_600,
        rem % 3_600 / 60,
        rem % 60
    )
}

/// Issue #92: if `destination` carries no usable file name, replace it with
/// `<download_dir>/whatsapp-<stamp>` (never overwriting an existing file). The
/// extension is added later from the file's content (`add_sniffed_extension`),
/// as the engine reports no MIME type here.
#[cfg(any(not(windows), test))]
pub fn name_unnamed(destination: &mut PathBuf, download_dir: &Path, stamp: &str) {
    if !is_unnamed(destination) {
        return;
    }
    let mut candidate = download_dir.join(format!("whatsapp-{stamp}"));
    let mut counter = 1;
    while candidate.exists() {
        candidate = download_dir.join(format!("whatsapp-{stamp} ({counter})"));
        counter += 1;
    }
    *destination = candidate;
}

/// File extension for well-known content, from its first bytes.
pub fn sniff_extension(head: &[u8]) -> Option<&'static str> {
    let starts = |m: &[u8]| head.starts_with(m);
    if starts(&[0xFF, 0xD8, 0xFF]) {
        Some("jpg")
    } else if starts(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if starts(b"GIF87a") || starts(b"GIF89a") {
        Some("gif")
    } else if head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP" {
        Some("webp")
    } else if starts(b"%PDF-") {
        Some("pdf")
    } else if head.len() >= 12 && &head[4..8] == b"ftyp" {
        Some("mp4")
    } else if starts(b"OggS") {
        Some("ogg")
    } else if starts(b"ID3") {
        Some("mp3")
    } else if starts(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some("webm")
    } else {
        None
    }
}

/// Spellings of one file type's extension. A name that already ends in one of
/// them can get the MIME type's own subtype appended on its way through the
/// page or the engine: `photo.jpg.jpeg`, `song.mp3.mpeg` (issue #123).
const EXTENSION_ALIASES: &[&[&str]] = &[
    &["jpg", "jpeg", "jpe", "jfif"],
    &["mp3", "mpeg", "mpga"],
    &["mpg", "mpeg"],
    &["tif", "tiff"],
    &["htm", "html"],
    &["m4a", "mp4"],
    &["m4v", "mp4"],
    &["mov", "quicktime"],
    &["3gp", "3gpp"],
    &["oga", "ogg"],
    &["txt", "plain"],
];

/// `name` without a trailing extension that only repeats the one before it in
/// another spelling (`IMG_1.jpg.jpeg` -> `IMG_1.jpg`, `a.MP3.mpeg` ->
/// `a.MP3`). Anything else, including two different types (`notes.txt.pdf`) or
/// a name that is only extensions, is returned unchanged.
pub fn drop_alias_extension(name: &str) -> &str {
    let Some((rest, last)) = name.rsplit_once('.') else {
        return name;
    };
    let Some((stem, previous)) = rest.rsplit_once('.') else {
        return name;
    };
    if stem.trim().is_empty() || previous.is_empty() || last.is_empty() {
        return name;
    }
    let (previous, last) = (previous.to_ascii_lowercase(), last.to_ascii_lowercase());
    let same_type = previous != last
        && EXTENSION_ALIASES
            .iter()
            .any(|group| group.contains(&previous.as_str()) && group.contains(&last.as_str()));
    if same_type {
        rest
    } else {
        name
    }
}

/// Apply [`drop_alias_extension`] to the file name of a download destination,
/// without taking the name of a file already there.
#[cfg(any(not(windows), test))]
pub fn fix_alias_extension(destination: &mut PathBuf) {
    let Some(name) = destination.file_name().and_then(|n| n.to_str()) else {
        return;
    };
    let fixed = drop_alias_extension(name);
    if fixed.len() == name.len() {
        return;
    }
    let fixed = fixed.to_string();
    destination.set_file_name(fixed);
    if destination.exists() {
        if let Some(dir) = destination.parent().map(Path::to_path_buf) {
            place_in(&dir, destination);
        }
    }
}

/// A finished download saved without any extension (a `blob:` download) gets
/// the one its content implies. Anything unrecognised, or any rename that
/// would overwrite a file, leaves the path alone.
pub fn add_sniffed_extension(path: PathBuf) -> PathBuf {
    use std::io::Read;
    if path.extension().is_some() {
        return path;
    }
    let mut head = [0u8; 16];
    let n = match std::fs::File::open(&path).and_then(|mut f| f.read(&mut head)) {
        Ok(n) => n,
        Err(_) => return path,
    };
    let Some(ext) = sniff_extension(&head[..n]) else {
        return path;
    };
    let mut name = path.as_os_str().to_os_string();
    name.push(format!(".{ext}"));
    let renamed = PathBuf::from(name);
    if renamed.exists() || std::fs::rename(&path, &renamed).is_err() {
        return path;
    }
    renamed
}

pub(crate) fn strip_verbatim(path: &Path) -> PathBuf {
    let s = path.as_os_str().to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}

/// Canonicalize `path` (or its nearest existing ancestor) and drop Windows'
/// `\\?\` verbatim prefix so 8.3 short paths (`HYPEAM~1`) and long paths
/// compare equal without pulling in an external crate.
fn normalize_existing_or_parent(path: &Path) -> PathBuf {
    if let Ok(canon) = std::fs::canonicalize(path) {
        return strip_verbatim(&canon);
    }
    let mut cur = path;
    let mut tail = Vec::new();
    while let (Some(name), Some(parent)) = (cur.file_name(), cur.parent()) {
        tail.push(name.to_os_string());
        if let Ok(canon) = std::fs::canonicalize(parent) {
            let mut out = strip_verbatim(&canon);
            for part in tail.into_iter().rev() {
                out.push(part);
            }
            return out;
        }
        cur = parent;
    }
    strip_verbatim(path)
}

#[cfg(any(windows, test))]
fn is_windows_reserved_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or("").trim_end_matches(' ');
    if stem.eq_ignore_ascii_case("CON")
        || stem.eq_ignore_ascii_case("PRN")
        || stem.eq_ignore_ascii_case("AUX")
        || stem.eq_ignore_ascii_case("NUL")
    {
        return true;
    }
    let bytes = stem.as_bytes();
    bytes.len() == 4
        && (bytes[..3].eq_ignore_ascii_case(b"COM") || bytes[..3].eq_ignore_ascii_case(b"LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

#[cfg(any(windows, test))]
pub(crate) fn sanitize_stage_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|&c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        "download".to_string()
    } else if is_windows_reserved_name(trimmed) {
        format!("_{trimmed}")
    } else {
        trimmed.to_string()
    }
}

fn path_starts_with(path: &Path, base: &Path) -> bool {
    let cand = normalize_existing_or_parent(path);
    let base = normalize_existing_or_parent(base);
    #[cfg(windows)]
    {
        let mut base_it = base.components();
        let mut cand_it = cand.components();
        loop {
            match (base_it.next(), cand_it.next()) {
                (None, _) => return true,
                (Some(_), None) => return false,
                (Some(b), Some(c)) => {
                    if !b
                        .as_os_str()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(&c.as_os_str().to_string_lossy())
                    {
                        return false;
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    {
        cand.starts_with(&base)
    }
}

/// Windows (issue #122): the Save As dialog used to run inside WebView2's
/// download-starting callback, and from the second download of a session on it
/// never produced a file. Downloads now land in a private staging folder first
/// and the dialog runs afterwards, off that callback, when the file is complete.
pub fn staging_dir() -> PathBuf {
    normalize_existing_or_parent(&std::env::temp_dir().join("zeph-downloads"))
}

/// A fresh, empty folder under [`staging_dir`] for one download, with the
/// suggested file name inside it.
#[cfg(any(windows, test))]
pub fn stage_destination(name: &str) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = staging_dir().join(format!("{}-{nanos}-{n}", std::process::id()));
    if let Err(e) = std::fs::create_dir_all(&dir) {
        crate::dlog::log(&format!("download: staging dir create failed: {e}"));
    }
    let dir = normalize_existing_or_parent(&dir);
    dir.join(sanitize_stage_filename(name))
}

pub fn is_staged(path: &Path) -> bool {
    path_starts_with(path, &staging_dir())
}

#[cfg(any(windows, test))]
fn is_retryable_move_error(err: &std::io::Error) -> bool {
    if err.kind() == std::io::ErrorKind::NotFound {
        return false;
    }
    // Windows ERROR_ACCESS_DENIED (5), ERROR_SHARING_VIOLATION (32),
    // ERROR_LOCK_VIOLATION (33), plus PermissionDenied across platforms.
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(any(windows, test))]
fn move_staged_once(from: &Path, to: &Path) -> std::io::Result<()> {
    if path_starts_with(from, to) && path_starts_with(to, from) {
        return Ok(());
    }
    if std::fs::rename(from, to).is_err() {
        std::fs::copy(from, to)?;
        let _ = std::fs::remove_file(from);
    }
    discard_staged(from);
    Ok(())
}

#[cfg(any(windows, test))]
fn move_staged_with_retries(
    from: &Path,
    to: &Path,
    max_attempts: usize,
    base_delay: std::time::Duration,
) -> std::io::Result<()> {
    let attempts = max_attempts.max(1);
    let mut last_err = None;
    for attempt in 0..attempts {
        match move_staged_once(from, to) {
            Ok(()) => return Ok(()),
            Err(e) => {
                let retryable = is_retryable_move_error(&e);
                last_err = Some(e);
                if !retryable || attempt + 1 >= attempts {
                    break;
                }
                if !base_delay.is_zero() {
                    std::thread::sleep(base_delay * (attempt as u32 + 1));
                }
            }
        }
    }
    Err(last_err.expect("at least one attempt ran"))
}

/// Move a finished file to where the user chose (rename, or copy + delete across
/// drives), retrying briefly on transient Windows file locks (Defender / WebView2),
/// then drop its staging folder.
#[cfg(any(windows, test))]
pub fn move_staged(from: &Path, to: &Path) -> std::io::Result<()> {
    move_staged_with_retries(from, to, 5, std::time::Duration::from_millis(60))
}

/// Build the initial `lpstrFile` value for Windows `GetSaveFileNameW`. Passing the
/// full path (with `lpstrInitialDir` left null) ensures Windows 10/11 opens in
/// `initial_dir` instead of overriding it with the process MRU history.
#[cfg(any(windows, test))]
pub(crate) fn save_dialog_initial_path(
    suggested_name: &str,
    initial_dir: Option<&Path>,
) -> PathBuf {
    let clean = sanitize_stage_filename(suggested_name);
    if let Some(dir) = initial_dir.filter(|d| d.is_dir()) {
        strip_verbatim(dir).join(clean)
    } else {
        PathBuf::from(clean)
    }
}

/// Delete a staged file and its (now empty) staging folder.
pub fn discard_staged(path: &Path) {
    let _ = std::fs::remove_file(path);
    if let Some(dir) = path.parent() {
        let root = staging_dir();
        if path_starts_with(dir, &root) && !path_starts_with(&root, dir) {
            let _ = std::fs::remove_dir(dir);
        }
    }
}

fn is_stale_staging_folder(name: &str, current_pid: u32) -> bool {
    let mut parts = name.split('-');
    let (Some(pid_str), Some(nanos), Some(counter), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return false;
    };
    let Ok(pid) = pid_str.parse::<u32>() else {
        return false;
    };
    pid != current_pid
        && !nanos.is_empty()
        && nanos.bytes().all(|b| b.is_ascii_digit())
        && !counter.is_empty()
        && counter.bytes().all(|b| b.is_ascii_digit())
}

fn sweep_staging_dir_in(root: &Path, current_pid: u32) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if !ft.is_dir() || ft.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if !is_stale_staging_folder(name_str, current_pid) {
            continue;
        }
        let path = entry.path();
        if path_starts_with(&path, root) && !path_starts_with(root, &path) {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// Best-effort startup sweep of leftover per-download staging folders from
/// earlier processes (e.g. after a crash or forced quit).
pub fn sweep_stale_staging() {
    sweep_staging_dir_in(&staging_dir(), std::process::id());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repeated_alias_extension_is_dropped() {
        assert_eq!(
            drop_alias_extension("IMG_20261124_164441.jpg.jpeg"),
            "IMG_20261124_164441.jpg"
        );
        assert_eq!(drop_alias_extension("Bodies.mp3.mpeg"), "Bodies.mp3");
        assert_eq!(drop_alias_extension("scan.TIF.tiff"), "scan.TIF");
        assert_eq!(drop_alias_extension("page.htm.HTML"), "page.htm");
        assert_eq!(drop_alias_extension("voice.m4a.mp4"), "voice.m4a");
        assert_eq!(drop_alias_extension("a.b.jpeg.jpg"), "a.b.jpeg");
    }

    #[test]
    fn other_names_are_left_alone() {
        for name in [
            "photo.jpg",
            "photo.jpeg",
            "photo",
            "notes.txt.pdf",
            "archive.tar.gz",
            "same.pdf.pdf",
            ".jpg.jpeg",
            "x..jpeg",
            "trailing.jpg.",
            "Report v1.2.mp3",
        ] {
            assert_eq!(drop_alias_extension(name), name, "{name}");
        }
    }

    #[test]
    fn a_destination_loses_only_the_repeated_extension() {
        let mut p = PathBuf::from("/tmp/dl/IMG_1.jpg.jpeg");
        fix_alias_extension(&mut p);
        assert_eq!(p, PathBuf::from("/tmp/dl/IMG_1.jpg"));
        let mut q = PathBuf::from("/tmp/dl/clip.mp4");
        fix_alias_extension(&mut q);
        assert_eq!(q, PathBuf::from("/tmp/dl/clip.mp4"));
        // Never the name of a file that is already there.
        let d = scratch("alias");
        std::fs::write(d.join("IMG_2.jpg"), b"x").unwrap();
        let mut r = d.join("IMG_2.jpg.jpeg");
        fix_alias_extension(&mut r);
        assert_eq!(r, d.join("IMG_2 (1).jpg"));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zeph-dl-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn validate_dir_accepts_a_writable_folder_and_leaves_nothing_behind() {
        let d = scratch("ok");
        assert!(validate_dir(&d).is_ok());
        assert_eq!(std::fs::read_dir(&d).unwrap().count(), 0);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn validate_dir_rejects_missing_and_file_paths() {
        let d = scratch("bad");
        assert!(validate_dir(&d.join("nope")).is_err());
        let f = d.join("file.txt");
        std::fs::write(&f, b"x").unwrap();
        assert!(validate_dir(&f).is_err());
        assert_eq!(configured_dir(Some(f.to_str().unwrap())), None);
        assert_eq!(configured_dir(None), None);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn validate_dir_rejects_a_read_only_folder() {
        use std::os::unix::fs::PermissionsExt;
        let d = scratch("ro");
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        // root ignores permission bits; only assert when they are enforced.
        if std::fs::write(d.join("t"), b"").is_err() {
            assert!(validate_dir(&d).is_err());
        }
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn place_in_keeps_the_name_and_never_overwrites() {
        let d = scratch("place");
        let mut dest = PathBuf::from("/home/u/Downloads/report.final.pdf");
        place_in(&d, &mut dest);
        assert_eq!(dest, d.join("report.final.pdf"));
        std::fs::write(&dest, b"1").unwrap();
        let mut again = PathBuf::from("/home/u/Downloads/report.final.pdf");
        place_in(&d, &mut again);
        assert_eq!(again, d.join("report (1).final.pdf"));
        let mut bare = PathBuf::from("/x/notes");
        place_in(&d, &mut bare);
        assert_eq!(bare, d.join("notes"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn finished_downloads_are_found_by_id_and_nothing_else() {
        let d = Downloads::default();
        let (a, pa) = d.finished("u1", Some("/dl/a.pdf".into())).unwrap();
        let (b, _) = d.finished("u2", Some("/dl/b.jpg".into())).unwrap();
        assert_ne!(a, b);
        assert_eq!(pa, PathBuf::from("/dl/a.pdf"));
        assert_eq!(d.path(a), Some("/dl/a.pdf".into()));
        assert_eq!(d.path(b), Some("/dl/b.jpg".into()));
        assert_eq!(d.path(999), None);
    }

    #[test]
    fn a_download_without_a_reported_path_uses_the_requested_destination() {
        let d = Downloads::default();
        d.requested("https://x/1", Path::new("/dl/video.mp4"));
        let (id, path) = d.finished("https://x/1", None).unwrap();
        assert_eq!(path, PathBuf::from("/dl/video.mp4"));
        assert_eq!(d.path(id), Some(path));
        // Unknown and failed downloads give nothing to open.
        assert!(d.finished("https://x/unknown", None).is_none());
        d.requested("https://x/2", Path::new("/dl/2.bin"));
        d.failed("https://x/2");
        assert!(d.finished("https://x/2", None).is_none());
    }

    #[test]
    fn the_record_is_bounded() {
        let d = Downloads::default();
        let (first, _) = d.finished("u", Some("/dl/0".into())).unwrap();
        for i in 1..=KEEP {
            d.finished("u", Some(format!("/dl/{i}").into())).unwrap();
        }
        assert_eq!(d.path(first), None, "the oldest entry is dropped");
        assert_eq!(d.0.lock().unwrap().finished.len(), KEEP);
    }

    #[test]
    fn programs_and_installers_are_never_opened() {
        for risky in [
            "setup.exe",
            "Invoice.PDF.exe",
            "tool.msi",
            "run.bat",
            "x.ps1",
            "a.js",
            "a.lnk",
            "app.AppImage",
            "install.sh",
            "pkg.deb",
            "x.desktop",
            "App.app",
            "Disk.dmg",
            "a.command",
            "a.jar",
            "macro.docm",
            "macro.xlsm",
            "page.html",
            "image.svg",
            "help.chm",
            "noextension",
            "weird.zzz",
        ] {
            assert!(is_risky(Path::new(risky)), "{risky}");
        }
        for fine in [
            "photo.jpg",
            "report.pdf",
            "song.mp3",
            "sheet.xlsx",
            "notes.txt",
            "a.zip",
        ] {
            assert!(!is_risky(Path::new(fine)), "{fine}");
        }
    }

    #[test]
    fn the_toast_gets_the_name_never_the_path() {
        let js = toast_js(Some((7, Path::new("/home/ada/Downloads/a \"b\".pdf"))));
        assert!(js.starts_with("window.__zephDownloadDone&&"));
        assert!(js.contains("\"id\":7"));
        assert!(js.contains(r#""name":"a \"b\".pdf""#), "{js}");
        assert!(js.contains("\"canOpen\":true"));
        assert!(js.contains("\"canPreview\":true"));
        assert!(!js.contains("/home/ada"), "{js}");
        assert!(toast_js(Some((8, Path::new("/dl/setup.exe")))).contains("\"canOpen\":false"));
        assert!(toast_js(Some((8, Path::new("/dl/setup.exe")))).contains("\"canPreview\":false"));
        assert!(toast_js(None).contains("\"ok\":false"));
        let batch = batch_toast_js(9, 4, "Receipts");
        assert!(batch.contains("\"batchCount\":4"));
        assert!(batch.contains("\"name\":\"Receipts\""));
    }

    #[test]
    fn record_finished_registers_path_for_toast_actions() {
        let d = Downloads::default();
        let id = d.record_finished(PathBuf::from("/tmp/folder/a.jpg"));
        assert_eq!(d.path(id), Some(PathBuf::from("/tmp/folder/a.jpg")));
    }

    #[test]
    fn unnamed_destinations_get_a_generated_name_inside_the_folder() {
        let d = scratch("unnamed");
        // wry: push("") onto the folder, then set_file_name(" (1)").
        for bad in [d.clone(), d.parent().unwrap().join(" (1)"), d.join("(2)")] {
            let mut dest = bad;
            name_unnamed(&mut dest, &d, "20261120-061700");
            assert_eq!(dest, d.join("whatsapp-20261120-061700"));
        }
        std::fs::write(d.join("whatsapp-20261120-061700"), b"x").unwrap();
        let mut dest = d.clone();
        name_unnamed(&mut dest, &d, "20261120-061700");
        assert_eq!(dest, d.join("whatsapp-20261120-061700 (1)"));
        // A real name is untouched.
        let mut real = d.join("photo.jpg");
        name_unnamed(&mut real, &d, "x");
        assert_eq!(real, d.join("photo.jpg"));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn timestamps_are_utc_civil_time() {
        assert_eq!(timestamp_name(0), "19700101-000000");
        assert_eq!(timestamp_name(1_700_000_000), "20231114-221320");
        assert_eq!(timestamp_name(951_782_400 + 86_399), "20000229-235959");
    }

    #[test]
    fn extension_follows_the_content() {
        assert_eq!(sniff_extension(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("jpg"));
        assert_eq!(sniff_extension(b"\x89PNG\r\n\x1a\n...."), Some("png"));
        assert_eq!(sniff_extension(b"RIFF\0\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(sniff_extension(b"\0\0\0\x18ftypmp42"), Some("mp4"));
        assert_eq!(sniff_extension(b"hello"), None);
        assert_eq!(sniff_extension(b""), None);
        let d = scratch("sniff");
        let f = d.join("whatsapp-1");
        std::fs::write(&f, b"GIF89a....").unwrap();
        assert_eq!(add_sniffed_extension(f), d.join("whatsapp-1.gif"));
        let unknown = d.join("blob");
        std::fs::write(&unknown, b"plain").unwrap();
        assert_eq!(add_sniffed_extension(unknown.clone()), unknown);
        let named = d.join("a.bin");
        std::fs::write(&named, b"GIF89a").unwrap();
        assert_eq!(add_sniffed_extension(named.clone()), named);
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn staged_downloads_are_unique_and_move_out() {
        let a = stage_destination("report.pdf");
        let b = stage_destination("report.pdf");
        assert_ne!(a, b, "two downloads never share a staging folder");
        assert!(is_staged(&a));
        assert_eq!(a.file_name().unwrap(), "report.pdf");
        // A name from the page cannot climb out of the staging folder.
        let c = stage_destination("../../evil.txt");
        assert!(is_staged(&c));
        assert_eq!(c.file_name().unwrap(), "evil.txt");

        std::fs::write(&a, b"%PDF-1").unwrap();
        let d = scratch("move");
        let target = d.join("saved.pdf");
        move_staged(&a, &target).unwrap();
        assert_eq!(std::fs::read(&target).unwrap(), b"%PDF-1");
        assert!(!a.exists());
        assert!(!a.parent().unwrap().exists(), "staging folder is removed");
        discard_staged(&b);
        discard_staged(&c);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn stage_destination_sanitizes_invalid_windows_chars_and_avoids_verbatim_prefix() {
        let p = stage_destination("bad<name>:test|?.pdf");
        let s = p.to_string_lossy();
        assert!(!s.starts_with(r"\\?\"), "unexpected verbatim prefix: {s}");
        let name = p.file_name().unwrap().to_string_lossy();
        assert!(
            !name.contains(['<', '>', ':', '"', '|', '?', '*']),
            "invalid Windows filename char left in: {name}"
        );
        assert!(name.ends_with(".pdf"), "{name}");
        discard_staged(&p);

        let empty = stage_destination("<>:?*.");
        assert_eq!(empty.file_name().unwrap(), "download");
        discard_staged(&empty);
    }

    #[test]
    fn is_staged_matches_canonical_long_and_case_variants_but_not_siblings() {
        let p = stage_destination("check.bin");
        assert!(is_staged(&p));

        // Differing ASCII case (Windows paths are case-insensitive).
        #[cfg(windows)]
        {
            let upper = PathBuf::from(p.to_string_lossy().to_ascii_uppercase());
            assert!(is_staged(&upper), "case variant should match: {upper:?}");

            // Canonical long path vs 8.3 short path form of TEMP.
            if let Ok(canon) = std::fs::canonicalize(p.parent().unwrap()) {
                let long = canon.to_string_lossy();
                let long =
                    PathBuf::from(long.strip_prefix(r"\\?\").unwrap_or(&long)).join("check.bin");
                assert!(
                    is_staged(&long),
                    "canonical long path should match: {long:?}"
                );
            }

            // Raw std::env::temp_dir() (which may be an 8.3 short path like HYPEAM~1).
            let raw_short = std::env::temp_dir()
                .join("zeph-downloads")
                .join(p.parent().unwrap().file_name().unwrap())
                .join("check.bin");
            assert!(
                is_staged(&raw_short),
                "short temp_dir path should match: {raw_short:?}"
            );
        }

        // Sibling directory with same prefix must never match.
        let mut sibling_dir = staging_dir();
        let dir_name = sibling_dir
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        sibling_dir.set_file_name(format!("{dir_name}-other"));
        assert!(!is_staged(&sibling_dir.join("check.bin")));

        discard_staged(&p);
    }

    #[test]
    fn staged_tracking_resolves_reported_missing_and_redirected_urls() {
        let d = Downloads::default();
        let staged_a = stage_destination("a.pdf");
        std::fs::write(&staged_a, b"%PDF-1").unwrap();
        d.requested_staged("blob:https://web.whatsapp.com/1", &staged_a);

        // Reported path matches even when passed without waiting for string equality, or with None.
        assert_eq!(
            d.take_staged("blob:https://web.whatsapp.com/1", None),
            Some(staged_a.clone())
        );
        // Consumed once.
        assert_eq!(d.take_staged("blob:https://web.whatsapp.com/1", None), None);

        // Failed download clears staged tracking.
        let staged_b = stage_destination("b.pdf");
        d.requested_staged("blob:https://web.whatsapp.com/2", &staged_b);
        d.failed("blob:https://web.whatsapp.com/2");
        assert_eq!(d.take_staged("blob:https://web.whatsapp.com/2", None), None);

        // Redirected URL (unknown to tracked map) still resolves when reported path is staged.
        assert_eq!(
            d.take_staged("https://cdn.example/redirected", Some(&staged_a)),
            Some(staged_a.clone())
        );

        // Non-staged request is never treated as staged.
        d.requested("https://example.com/plain", Path::new("/dl/plain.txt"));
        assert_eq!(
            d.take_staged(
                "https://example.com/plain",
                Some(Path::new("/dl/plain.txt"))
            ),
            None
        );

        discard_staged(&staged_a);
        discard_staged(&staged_b);
    }

    #[test]
    fn previewable_extensions_match_preview_classifier() {
        for name in [
            "contact.vcf",
            "invite.ics",
            "captions.srt",
            "captions.vtt",
            "photo.jfif",
            "deck.ppsx",
            "sheet.xlsm",
            "doc.docm",
            "notes.TEX",
        ] {
            assert!(
                is_previewable(Path::new(name)),
                "{name} should be previewable"
            );
        }
        assert!(!is_previewable(Path::new("installer.exe")));
        assert!(!is_previewable(Path::new("README")));
    }

    #[test]
    fn save_failed_toast_marks_save_failure_without_success() {
        let js = save_failed_toast_js();
        assert!(js.starts_with("window.__zephDownloadDone&&"));
        assert!(js.contains("\"ok\":false"), "{js}");
        assert!(js.contains("\"saveFailed\":true"), "{js}");
        assert!(!js.contains("\"ok\":true"), "{js}");
    }

    #[test]
    fn move_staged_retries_transient_errors_and_surfaces_failures() {
        let not_found = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert!(!is_retryable_move_error(&not_found));
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(is_retryable_move_error(&denied));
        let sharing = std::io::Error::from_raw_os_error(32);
        assert!(is_retryable_move_error(&sharing));

        let src = stage_destination("missing-dir.bin");
        std::fs::write(&src, b"hello").unwrap();
        let missing_target = scratch("missing-parent")
            .join("does-not-exist")
            .join("out.bin");
        let _ = std::fs::remove_dir_all(missing_target.parent().unwrap());
        let err = move_staged_with_retries(&src, &missing_target, 3, std::time::Duration::ZERO);
        assert!(err.is_err(), "missing destination directory must fail");
        assert!(
            src.exists(),
            "failed move keeps staged file for caller cleanup"
        );

        // Same-path move must not truncate or delete the file.
        move_staged_with_retries(&src, &src, 2, std::time::Duration::ZERO).unwrap();
        assert_eq!(std::fs::read(&src).unwrap(), b"hello");

        discard_staged(&src);
        let _ = std::fs::remove_dir_all(scratch("missing-parent"));
    }

    #[test]
    fn requested_and_staged_evict_oldest_entries_deterministically() {
        let d = Downloads::default();
        for i in 0..KEEP {
            d.requested(
                &format!("https://example.com/r/{i}"),
                Path::new(&format!("/dl/r-{i}.bin")),
            );
        }
        // Refreshing entry 0 makes entry 1 the oldest.
        d.requested("https://example.com/r/0", Path::new("/dl/r-0-new.bin"));
        // Inserting two more entries must evict only 1 and 2, keeping 0 and 3..KEEP+2.
        d.requested(
            &format!("https://example.com/r/{KEEP}"),
            Path::new("/dl/r-extra-1.bin"),
        );
        d.requested(
            &format!("https://example.com/r/{}", KEEP + 1),
            Path::new("/dl/r-extra-2.bin"),
        );

        assert_eq!(d.finished("https://example.com/r/1", None), None);
        assert_eq!(d.finished("https://example.com/r/2", None), None);
        assert_eq!(
            d.finished("https://example.com/r/0", None).map(|(_, p)| p),
            Some(PathBuf::from("/dl/r-0-new.bin"))
        );
        assert_eq!(
            d.finished("https://example.com/r/3", None).map(|(_, p)| p),
            Some(PathBuf::from("/dl/r-3.bin"))
        );
        assert_eq!(
            d.finished(&format!("https://example.com/r/{}", KEEP + 1), None)
                .map(|(_, p)| p),
            Some(PathBuf::from("/dl/r-extra-2.bin"))
        );

        let staged = Downloads::default();
        for i in 0..KEEP {
            staged.requested_staged(
                &format!("blob:https://web.whatsapp.com/s/{i}"),
                Path::new(&format!("/tmp/zeph-downloads/1-1-{i}/f.bin")),
            );
        }
        staged.requested_staged(
            &format!("blob:https://web.whatsapp.com/s/{KEEP}"),
            Path::new("/tmp/zeph-downloads/1-1-extra/f.bin"),
        );

        assert_eq!(
            staged.take_staged("blob:https://web.whatsapp.com/s/0", None),
            None
        );
        assert_eq!(
            staged.take_staged("blob:https://web.whatsapp.com/s/1", None),
            Some(PathBuf::from("/tmp/zeph-downloads/1-1-1/f.bin"))
        );
        assert_eq!(
            staged.take_staged(&format!("blob:https://web.whatsapp.com/s/{KEEP}"), None),
            Some(PathBuf::from("/tmp/zeph-downloads/1-1-extra/f.bin"))
        );
    }

    #[test]
    fn sweep_stale_staging_removes_leftover_folders_and_keeps_active_or_unrelated() {
        let root = scratch("sweep-staging");
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();

        let current_pid = 424242u32;
        let stale = root.join("999999-1700000000000-0");
        std::fs::create_dir_all(&stale).unwrap();
        std::fs::write(stale.join("leftover.pdf"), b"pdf").unwrap();

        let active = root.join(format!("{current_pid}-1700000000000-1"));
        std::fs::create_dir_all(&active).unwrap();
        std::fs::write(active.join("in-flight.pdf"), b"pdf").unwrap();

        let unrelated = root.join("not-a-stage-folder");
        std::fs::create_dir_all(&unrelated).unwrap();
        std::fs::write(unrelated.join("keep.txt"), b"keep").unwrap();

        let stray_file = root.join("note.txt");
        std::fs::write(&stray_file, b"note").unwrap();

        #[cfg(unix)]
        let outside = {
            let out = scratch("sweep-staging-outside");
            let _ = std::fs::remove_dir_all(&out);
            std::fs::create_dir_all(&out).unwrap();
            std::fs::write(out.join("victim.txt"), b"safe").unwrap();
            std::os::unix::fs::symlink(&out, root.join("888888-1700000000000-2")).unwrap();
            out
        };

        sweep_staging_dir_in(&root, current_pid);

        assert!(!stale.exists(), "stale staging folder should be removed");
        assert!(active.exists(), "current process staging folder must stay");
        assert!(unrelated.exists(), "unrelated folder must stay");
        assert!(stray_file.exists(), "plain files must stay");
        #[cfg(unix)]
        {
            assert!(
                outside.join("victim.txt").exists(),
                "symlink target outside staging_dir must never be removed"
            );
            let _ = std::fs::remove_dir_all(&outside);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn sanitize_stage_filename_guards_windows_reserved_device_names() {
        for (input, expected) in [
            ("CON", "_CON"),
            ("prn", "_prn"),
            ("Aux", "_Aux"),
            ("NUL", "_NUL"),
            ("COM1", "_COM1"),
            ("com9", "_com9"),
            ("LPT1", "_LPT1"),
            ("lpt9", "_lpt9"),
            ("CON.txt", "_CON.txt"),
            ("nul.tar.gz", "_nul.tar.gz"),
            ("LPT3 .pdf", "_LPT3 .pdf"),
            ("path/to/CON.pdf", "_CON.pdf"),
            ("COM0.txt", "COM0.txt"),
            ("COM10.txt", "COM10.txt"),
            ("LPT0", "LPT0"),
            ("LPT10.bin", "LPT10.bin"),
            ("console.log", "console.log"),
            ("null.json", "null.json"),
            ("normal.pdf", "normal.pdf"),
        ] {
            assert_eq!(sanitize_stage_filename(input), expected, "input={input}");
        }
    }

    #[test]
    fn preferred_save_dir_remembers_last_folder_and_resets_on_clear_or_removal() {
        let configured = scratch("pref-configured");
        let fallback = scratch("pref-fallback");
        let chosen = scratch("pref-chosen");
        let downloads = Downloads::default();

        // Without a remembered folder, configured wins over fallback; fallback is used alone.
        assert_eq!(
            downloads.preferred_save_dir(None, Some(fallback.clone())),
            Some(fallback.clone())
        );
        assert_eq!(
            downloads.preferred_save_dir(configured.to_str(), Some(fallback.clone())),
            Some(configured.clone())
        );

        // Remembering a saved file path overrides configured and fallback during the session.
        downloads.remember_save_dir(&chosen.join("photo.png"));
        assert_eq!(
            downloads.preferred_save_dir(configured.to_str(), Some(fallback.clone())),
            Some(chosen.clone())
        );

        // Clearing forgets the remembered folder and reverts to configured.
        downloads.clear_last_save_dir();
        assert_eq!(
            downloads.preferred_save_dir(configured.to_str(), Some(fallback.clone())),
            Some(configured.clone())
        );

        // Removing the remembered folder on disk also clears it cleanly.
        downloads.remember_save_folder(&chosen);
        std::fs::remove_dir_all(&chosen).unwrap();
        assert_eq!(
            downloads.preferred_save_dir(configured.to_str(), Some(fallback.clone())),
            Some(configured.clone())
        );

        let _ = std::fs::remove_dir_all(&configured);
        let _ = std::fs::remove_dir_all(&fallback);
    }

    #[test]
    fn save_dialog_initial_path_joins_existing_dir_and_sanitizes_name() {
        let dir = scratch("dialog-init");
        assert_eq!(
            save_dialog_initial_path("path/to/CON.pdf", Some(&dir)),
            strip_verbatim(&dir).join("_CON.pdf")
        );
        assert_eq!(
            save_dialog_initial_path("report.pdf", None),
            PathBuf::from("report.pdf")
        );
        let missing = dir.join("does-not-exist");
        assert_eq!(
            save_dialog_initial_path("report.pdf", Some(&missing)),
            PathBuf::from("report.pdf")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
