//! Sandboxed in-app file preview window and document/archive parsers.
//!
//! Files received in WhatsApp are parsed into safe, structured JSON payloads
//! (never raw HTML) and rendered inside a dedicated local Tauri window (`preview`).
//! Quick-Peek from chat holds the file only in staging storage and removes it
//! automatically when the preview closes unless the user saves or opens it.

mod colors;
mod docx;
mod docx_lists;
mod docx_props;
mod numfmt;
mod sheet;
mod slides;
mod text;
mod xml;

use crate::archive::{self, ZipEntryInfo};
use crate::i18n::{tr, trf};
use docx::DocxDocument;
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::Reader;
use serde::Serialize;
use sheet::SheetData;
use slides::Deck;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Webview, WebviewUrl, WebviewWindowBuilder};

const MAX_IMAGE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 50 * 1024 * 1024;
const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 80 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
const MAX_RTF_BYTES: usize = 24 * 1024 * 1024;
const ARMED_TTL: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct PreviewState(Arc<Mutex<PreviewInner>>);

#[derive(Default)]
struct PreviewInner {
    next_id: u64,
    current: Option<PreviewSession>,
    armed: HashMap<String, Instant>,
    temps_until_exit: Vec<PathBuf>,
    in_use: HashMap<PathBuf, usize>,
    pending_discard: HashSet<PathBuf>,
}

struct StagedLease {
    inner: Arc<Mutex<PreviewInner>>,
    path: Option<PathBuf>,
}

impl Drop for StagedLease {
    fn drop(&mut self) {
        if let Some(path) = self.path.take() {
            release_staged_path(&self.inner, &path);
        }
    }
}

fn retire_temp_path(
    inner: &mut PreviewInner,
    path: PathBuf,
    keep_until_exit: bool,
) -> Option<PathBuf> {
    if keep_until_exit {
        if !inner.temps_until_exit.iter().any(|p| p == &path) {
            inner.temps_until_exit.push(path);
        }
        None
    } else if inner.in_use.get(&path).copied().unwrap_or(0) > 0 {
        inner.pending_discard.insert(path);
        None
    } else {
        inner.pending_discard.remove(&path);
        Some(path)
    }
}

fn release_staged_path(state: &Arc<Mutex<PreviewInner>>, path: &Path) {
    let discard = {
        let mut inner = state.lock().unwrap_or_else(|e| e.into_inner());
        let remaining = match inner.in_use.get_mut(path) {
            Some(count) if *count > 1 => {
                *count -= 1;
                *count
            }
            Some(_) => {
                inner.in_use.remove(path);
                0
            }
            None => 0,
        };
        if remaining == 0
            && inner.pending_discard.remove(path)
            && !inner.temps_until_exit.iter().any(|p| p == path)
            && inner.current.as_ref().is_none_or(|s| s.path != path)
        {
            Some(path.to_path_buf())
        } else {
            None
        }
    };
    if let Some(old) = discard {
        crate::downloads::discard_staged(&old);
    }
}

#[derive(Clone)]
struct PreviewSession {
    id: u64,
    path: PathBuf,
    name: String,
    is_temp: bool,
    keep_until_exit: bool,
    extracted_sample: Option<PathBuf>,
}

impl PreviewState {
    /// Mark the next completed download on account webview `label` for in-app preview.
    pub fn arm(&self, label: &str) {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.armed.retain(|_, t| t.elapsed() < ARMED_TTL);
        inner.armed.insert(label.to_string(), Instant::now());
    }

    /// Consume the one-shot Quick-Peek flag for `label` if it has not expired.
    pub fn take_armed(&self, label: &str) -> bool {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.armed.retain(|_, t| t.elapsed() < ARMED_TTL);
        inner.armed.remove(label).is_some()
    }

    /// Peek without consuming whether `label` currently has a fresh Quick-Peek armed.
    pub fn is_armed(&self, label: &str) -> bool {
        let inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .armed
            .get(label)
            .is_some_and(|t| t.elapsed() < ARMED_TTL)
    }

    fn acquire_current_session(&self) -> Option<(PreviewSession, StagedLease)> {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let session = inner.current.clone()?;
        let lease_path = if session.is_temp {
            *inner.in_use.entry(session.path.clone()).or_insert(0) += 1;
            Some(session.path.clone())
        } else {
            None
        };
        Some((
            session,
            StagedLease {
                inner: Arc::clone(&self.0),
                path: lease_path,
            },
        ))
    }

    fn finish_save(
        &self,
        session_id: u64,
        src_path: &Path,
        was_temp: bool,
        dest: PathBuf,
        new_name: String,
    ) -> bool {
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let same_path = dest == src_path;
        let mut keep_until_exit = false;
        let still_current = if let Some(s) = inner.current.as_mut().filter(|s| s.id == session_id) {
            keep_until_exit = s.keep_until_exit;
            s.path = dest;
            s.name = new_name;
            s.is_temp = false;
            s.keep_until_exit = false;
            true
        } else {
            false
        };
        if same_path {
            inner.pending_discard.remove(src_path);
        } else if still_current && was_temp && crate::downloads::is_staged(src_path) {
            if keep_until_exit {
                if !inner.temps_until_exit.iter().any(|p| p == src_path) {
                    inner.temps_until_exit.push(src_path.to_path_buf());
                }
            } else {
                inner.pending_discard.insert(src_path.to_path_buf());
            }
        }
        still_current
    }

    fn start_session(&self, path: PathBuf, is_temp: bool) -> (u64, String) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "preview".into());
        let mut discard = None;
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        inner.pending_discard.remove(&path);
        if let Some(prev) = inner.current.take() {
            if prev.is_temp && prev.path != path {
                discard = retire_temp_path(&mut inner, prev.path, prev.keep_until_exit);
            }
        }
        inner.next_id += 1;
        let id = inner.next_id;
        inner.current = Some(PreviewSession {
            id,
            path,
            name: name.clone(),
            is_temp,
            keep_until_exit: false,
            extracted_sample: None,
        });
        drop(inner);
        if let Some(old) = discard {
            crate::downloads::discard_staged(&old);
        }
        (id, name)
    }

    /// Clean up the active staged temp file when the preview window is closed.
    pub fn cleanup_current(&self) {
        let mut discard = None;
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = inner.current.take() {
            if prev.is_temp {
                discard = retire_temp_path(&mut inner, prev.path, prev.keep_until_exit);
            }
        }
        drop(inner);
        if let Some(old) = discard {
            crate::downloads::discard_staged(&old);
        }
    }

    /// Best-effort cleanup of any remaining staged preview files on app exit.
    pub fn cleanup_on_exit(&self) {
        let mut paths = Vec::new();
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = inner.current.take() {
            if prev.is_temp {
                paths.push(prev.path);
            }
        }
        paths.append(&mut inner.temps_until_exit);
        paths.extend(inner.pending_discard.drain());
        drop(inner);
        for p in paths {
            crate::downloads::discard_staged(&p);
        }
    }
}

fn ensure_preview_window(window: &Webview, app: &AppHandle) -> Result<(), String> {
    if window.label() != "preview"
        || !window
            .url()
            .is_ok_and(|u| crate::integration::local_url(&u))
    {
        return Err("forbidden".into());
    }
    crate::lock::require_unlocked(app)
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "content_type", rename_all = "snake_case")]
pub enum PreviewContent {
    Image {
        mime: String,
        data_b64: String,
    },
    Pdf {
        data_b64: String,
    },
    Docx(Box<DocxDocument>),
    Xlsx {
        sheets: Vec<SheetData>,
    },
    Pptx(Deck),
    Markdown {
        text: String,
        truncated: bool,
    },
    Csv {
        rows: Vec<Vec<String>>,
        raw: String,
        truncated: bool,
    },
    Text {
        text: String,
        language: String,
        truncated: bool,
    },
    Media {
        media_type: String,
        mime: String,
        data_b64: String,
    },
    Zip {
        entries: Vec<ZipEntryInfo>,
        total_files: usize,
        total_uncompressed: u64,
    },
    Unsupported {
        reason: String,
    },
}

#[derive(Debug, Clone, Serialize)]
pub struct PreviewPayload {
    pub id: u64,
    pub name: String,
    pub ext: String,
    pub size_bytes: u64,
    pub is_temp: bool,
    pub can_open: bool,
    pub can_reveal: bool,
    #[serde(flatten)]
    pub content: PreviewContent,
}

#[derive(Debug, Clone, Serialize)]
pub struct SaveResult {
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExtractResultView {
    pub count: usize,
    pub folder_name: String,
    pub skipped: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Image(&'static str),
    Pdf,
    Docx,
    Rtf,
    Xlsx,
    Pptx,
    Markdown,
    Csv(char),
    Text(&'static str),
    Audio(&'static str),
    Video(&'static str),
    Zip,
    Unsupported,
}

pub fn classify_extension(ext: &str) -> FileKind {
    match ext.to_ascii_lowercase().as_str() {
        "png" => FileKind::Image("image/png"),
        "jpg" | "jpeg" | "jpe" | "jfif" => FileKind::Image("image/jpeg"),
        "webp" => FileKind::Image("image/webp"),
        "gif" => FileKind::Image("image/gif"),
        "bmp" => FileKind::Image("image/bmp"),
        "avif" => FileKind::Image("image/avif"),
        "ico" => FileKind::Image("image/x-icon"),
        "svg" => FileKind::Image("image/svg+xml"),
        "pdf" => FileKind::Pdf,
        "docx" | "docm" | "dotx" => FileKind::Docx,
        "xlsx" | "xlsm" | "xltx" => FileKind::Xlsx,
        "pptx" | "pptm" | "ppsx" | "potx" => FileKind::Pptx,
        "rtf" => FileKind::Rtf,
        "md" | "markdown" => FileKind::Markdown,
        "csv" => FileKind::Csv(','),
        "tsv" => FileKind::Csv('\t'),
        "json" => FileKind::Text("json"),
        "xml" | "html" | "htm" => FileKind::Text("xml"),
        "yaml" | "yml" => FileKind::Text("yaml"),
        "toml" | "ini" | "cfg" | "conf" | "properties" => FileKind::Text("ini"),
        "rs" => FileKind::Text("rust"),
        "js" | "mjs" | "cjs" | "jsx" => FileKind::Text("javascript"),
        "ts" | "tsx" => FileKind::Text("typescript"),
        "py" => FileKind::Text("python"),
        "go" => FileKind::Text("go"),
        "java" | "c" | "cpp" | "h" | "hpp" | "cs" | "kt" | "dart" | "swift" | "php" => {
            FileKind::Text("clike")
        }
        "css" | "scss" => FileKind::Text("css"),
        "sql" => FileKind::Text("sql"),
        "sh" | "bash" | "ps1" | "bat" => FileKind::Text("shell"),
        "txt" | "log" | "srt" | "vtt" | "ics" | "vcf" | "tex" => FileKind::Text("plain"),
        "mp3" => FileKind::Audio("audio/mpeg"),
        "m4a" | "aac" => FileKind::Audio("audio/mp4"),
        "ogg" | "oga" | "opus" => FileKind::Audio("audio/ogg"),
        "wav" => FileKind::Audio("audio/wav"),
        "flac" => FileKind::Audio("audio/flac"),
        "mp4" | "m4v" => FileKind::Video("video/mp4"),
        "mov" => FileKind::Video("video/quicktime"),
        "webm" => FileKind::Video("video/webm"),
        "mkv" => FileKind::Video("video/x-matroska"),
        "zip" => FileKind::Zip,
        _ => FileKind::Unsupported,
    }
}

fn read_capped_bytes(path: &Path, max_bytes: usize) -> Result<(Vec<u8>, bool), String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    let mut limited = (&mut f).take(max_bytes as u64 + 1);
    limited.read_to_end(&mut buf).map_err(|e| e.to_string())?;
    let truncated = buf.len() > max_bytes;
    if truncated {
        buf.truncate(max_bytes);
    }
    Ok((buf, truncated))
}

fn read_text(path: &Path) -> Result<(String, bool), String> {
    let (bytes, truncated) = read_capped_bytes(path, MAX_TEXT_BYTES)?;
    Ok((text::decode(&bytes, truncated), truncated))
}

fn unreadable(reason: &str) -> PreviewContent {
    PreviewContent::Unsupported {
        reason: trf("Não foi possível ler o documento: {0}", &[&reason]),
    }
}

fn size_limit_reason(limit_bytes: u64) -> String {
    let mb = limit_bytes.div_ceil(1024 * 1024);
    trf("Arquivo grande demais para visualização ({0} MB).", &[&mb])
}

fn build_payload(session: &PreviewSession) -> Result<PreviewPayload, String> {
    let meta = std::fs::metadata(&session.path)
        .map_err(|_| tr("Arquivo não encontrado ou já removido.").into_owned())?;
    let size_bytes = meta.len();
    let ext = session
        .path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();

    let content = match classify_extension(&ext) {
        FileKind::Image(mime) => {
            if size_bytes > MAX_IMAGE_BYTES {
                PreviewContent::Unsupported {
                    reason: size_limit_reason(MAX_IMAGE_BYTES),
                }
            } else {
                let bytes = std::fs::read(&session.path).map_err(|e| e.to_string())?;
                PreviewContent::Image {
                    mime: mime.into(),
                    data_b64: crate::window::base64_encode(&bytes),
                }
            }
        }
        FileKind::Pdf => {
            if size_bytes > MAX_PDF_BYTES {
                PreviewContent::Unsupported {
                    reason: size_limit_reason(MAX_PDF_BYTES),
                }
            } else {
                let bytes = std::fs::read(&session.path).map_err(|e| e.to_string())?;
                PreviewContent::Pdf {
                    data_b64: crate::window::base64_encode(&bytes),
                }
            }
        }
        FileKind::Audio(mime) => {
            if size_bytes > MAX_AUDIO_BYTES {
                PreviewContent::Unsupported {
                    reason: size_limit_reason(MAX_AUDIO_BYTES),
                }
            } else {
                let bytes = std::fs::read(&session.path).map_err(|e| e.to_string())?;
                PreviewContent::Media {
                    media_type: "audio".into(),
                    mime: mime.into(),
                    data_b64: crate::window::base64_encode(&bytes),
                }
            }
        }
        FileKind::Video(mime) => {
            if size_bytes > MAX_VIDEO_BYTES {
                PreviewContent::Unsupported {
                    reason: size_limit_reason(MAX_VIDEO_BYTES),
                }
            } else {
                let bytes = std::fs::read(&session.path).map_err(|e| e.to_string())?;
                PreviewContent::Media {
                    media_type: "video".into(),
                    mime: mime.into(),
                    data_b64: crate::window::base64_encode(&bytes),
                }
            }
        }
        FileKind::Markdown => {
            let (text, truncated) = read_text(&session.path)?;
            PreviewContent::Markdown { text, truncated }
        }
        FileKind::Csv(preferred) => {
            let (raw, cut) = read_text(&session.path)?;
            let delimiter = if preferred == '\t' {
                '\t'
            } else {
                sheet::detect_csv_delimiter(&raw)
            };
            let (rows, more) = sheet::parse_csv(&raw, delimiter, sheet::MAX_ROWS);
            PreviewContent::Csv {
                rows,
                raw,
                truncated: cut || more,
            }
        }
        FileKind::Text(language) => {
            let (text, truncated) = read_text(&session.path)?;
            PreviewContent::Text {
                text,
                language: language.into(),
                truncated,
            }
        }
        FileKind::Rtf => {
            let (bytes, truncated) = read_capped_bytes(&session.path, MAX_RTF_BYTES)?;
            match text::parse_rtf(&bytes) {
                Ok(mut doc) => {
                    doc.truncated |= truncated;
                    PreviewContent::Docx(Box::new(doc))
                }
                Err(_) => PreviewContent::Text {
                    text: text::decode(&bytes, truncated),
                    language: "plain".into(),
                    truncated,
                },
            }
        }
        FileKind::Docx => match docx::parse_docx(&session.path) {
            Ok(doc) => PreviewContent::Docx(Box::new(doc)),
            Err(e) => unreadable(&e),
        },
        FileKind::Xlsx => match sheet::parse_xlsx(&session.path) {
            Ok(sheets) => PreviewContent::Xlsx { sheets },
            Err(e) => unreadable(&e),
        },
        FileKind::Pptx => match slides::parse_pptx(&session.path) {
            Ok(deck) => PreviewContent::Pptx(deck),
            Err(e) => unreadable(&e),
        },
        FileKind::Zip => match archive::list_entries(&session.path) {
            Ok(entries) => {
                let total_files = entries.iter().filter(|e| !e.is_dir).count();
                let total_uncompressed = entries.iter().map(|e| e.uncompressed_size).sum();
                PreviewContent::Zip {
                    entries,
                    total_files,
                    total_uncompressed,
                }
            }
            Err(e) => PreviewContent::Unsupported { reason: e },
        },
        FileKind::Unsupported => PreviewContent::Unsupported {
            reason: tr("Visualização não disponível para este tipo de arquivo.").into_owned(),
        },
    };

    Ok(PreviewPayload {
        id: session.id,
        name: session.name.clone(),
        ext,
        size_bytes,
        is_temp: session.is_temp,
        can_open: !crate::downloads::is_risky(&session.path),
        can_reveal: !session.is_temp || session.extracted_sample.is_some(),
        content,
    })
}

fn append_ref(out: &mut String, e: &BytesRef<'_>) {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        out.push(ch);
    } else if let Ok(name) = e.decode() {
        if let Some(resolved) = resolve_xml_entity(&name) {
            out.push_str(resolved);
        }
    }
}

fn attr_local_value(e: &BytesStart<'_>, reader: &Reader<&[u8]>, local: &[u8]) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.local_name().as_ref() == local {
            if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                return Some(v.into_owned());
            }
        }
    }
    None
}

fn is_safe_href(href: &str) -> bool {
    let lower = href.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

fn resolve_rel_target(base_dir: &str, target: &str) -> String {
    let trimmed = target.trim();
    if let Some(abs) = trimmed.strip_prefix('/') {
        return abs.trim_start_matches('/').to_string();
    }
    let mut parts: Vec<&str> = base_dir.split('/').filter(|s| !s.is_empty()).collect();
    for seg in trimmed.split(['/', '\\']) {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

#[derive(Default)]
struct Rels {
    links: HashMap<String, String>,
    images: HashMap<String, String>,
    targets: HashMap<String, String>,
}

fn parse_rels(xml_bytes: &[u8], base_dir: &str) -> Rels {
    let mut out = Rels {
        links: HashMap::new(),
        images: HashMap::new(),
        targets: HashMap::new(),
    };
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return out;
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if e.local_name().as_ref() == b"Relationship" =>
            {
                let id = attr_local_value(e, &reader, b"Id").unwrap_or_default();
                let kind = attr_local_value(e, &reader, b"Type").unwrap_or_default();
                let target = attr_local_value(e, &reader, b"Target").unwrap_or_default();
                let external = attr_local_value(e, &reader, b"TargetMode")
                    .is_some_and(|m| m.eq_ignore_ascii_case("External"));
                if id.is_empty() || target.is_empty() {
                    buf.clear();
                    continue;
                }
                if kind.ends_with("/hyperlink") || external {
                    if is_safe_href(&target) {
                        out.links.insert(id, target);
                    }
                } else {
                    let resolved = resolve_rel_target(base_dir, &target);
                    if kind.ends_with("/image") {
                        out.images.insert(id.clone(), resolved.clone());
                    }
                    out.targets.insert(id, resolved);
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn image_data_url(zip_entry_name: &str, bytes: &[u8]) -> Option<String> {
    let ext = zip_entry_name.rsplit('.').next()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => return None,
    };
    let mut out = format!("data:{mime};base64,");
    crate::window::base64_encode_into(&mut out, bytes);
    Some(out)
}

/// Open (or reuse) the singleton local preview window for `path`.
pub fn open_preview_window(app: &AppHandle, path: PathBuf, is_temp: bool) {
    let (id, name) = app.state::<PreviewState>().start_session(path, is_temp);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window("preview") {
            let _ = w.set_title(&format!("Zeph — {name}"));
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            let _ = w.eval(format!(
                "window.__zephPreviewLoad&&window.__zephPreviewLoad({id});"
            ));
            return;
        }
        let icon = crate::appicon::current(&handle);
        let mut builder =
            WebviewWindowBuilder::new(&handle, "preview", WebviewUrl::App("preview.html".into()))
                .title(format!("Zeph — {name}"))
                .inner_size(960.0, 720.0)
                .min_inner_size(520.0, 400.0)
                .center()
                .focused(true)
                .initialization_script(crate::i18n::init_script())
                .initialization_script(crate::theme::init_script())
                .initialization_script(crate::look::init_script(&handle))
                .on_navigation(crate::integration::local_url);
        if let Some(dir) = handle
            .path()
            .app_data_dir()
            .ok()
            .map(|d| d.join("management"))
        {
            builder = builder.data_directory(dir);
        }
        let built = builder.icon(icon.big.clone()).and_then(|b| b.build());
        match built {
            Ok(win) => {
                crate::dlog::log("preview: window opened");
                crate::appicon::set_taskbar_icon(&win.as_ref().window(), &icon);
                let a = handle.clone();
                win.on_window_event(move |event| {
                    if let tauri::WindowEvent::Destroyed = event {
                        a.state::<PreviewState>().cleanup_current();
                    }
                });
            }
            Err(e) => {
                crate::dlog::log(&format!("preview: window build failed: {e}"));
            }
        }
    });
}

/// Arm Quick-Peek from an in-chat document card before clicking its download button.
#[tauri::command]
pub fn arm_preview_next(window: Webview, app: AppHandle) -> Result<(), String> {
    crate::integration::remote(&window)?;
    crate::lock::require_unlocked(&app)?;
    crate::dlog::log("preview: armed");
    app.state::<PreviewState>().arm(window.label());
    Ok(())
}

/// Open the download identified by `id` in the local preview window.
#[tauri::command]
pub fn preview_download(window: Webview, app: AppHandle, id: u64) -> Result<(), String> {
    crate::integration::remote(&window)?;
    crate::lock::require_unlocked(&app)?;
    let path = app
        .state::<crate::downloads::Downloads>()
        .path(id)
        .ok_or_else(|| tr("Download não encontrado").into_owned())?;
    open_preview_window(&app, path, false);
    Ok(())
}

/// Read & parse the currently loaded preview file for `preview.html`.
#[tauri::command]
pub async fn get_preview_data(window: Webview, app: AppHandle) -> Result<PreviewPayload, String> {
    ensure_preview_window(&window, &app)?;
    let (session, lease) = app
        .state::<PreviewState>()
        .acquire_current_session()
        .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?;
    tauri::async_runtime::spawn_blocking(move || {
        let _lease = lease;
        build_payload(&session)
    })
    .await
    .map_err(|e| e.to_string())?
}

fn copy_preview_file(src_path: &Path, dest: &Path) -> Result<(), String> {
    if dest != src_path {
        std::fs::copy(src_path, dest).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Prompt Save As for the previewed file, persist it, and record it in `Downloads`.
#[tauri::command]
pub async fn save_preview_as(
    window: Webview,
    app: AppHandle,
) -> Result<Option<SaveResult>, String> {
    ensure_preview_window(&window, &app)?;
    let (session, lease) = app
        .state::<PreviewState>()
        .acquire_current_session()
        .ok_or_else(|| tr("Nenhum arquivo para salvar.").into_owned())?;
    let (session_id, src_path, suggested, is_temp) =
        (session.id, session.path, session.name, session.is_temp);

    let app_clone = app.clone();
    let parent_win = window.window();
    let src_for_copy = src_path.clone();
    let dest = tauri::async_runtime::spawn_blocking(move || -> Result<Option<PathBuf>, String> {
        let Some(dest) = crate::window::save_as_dialog(&app_clone, &parent_win, &suggested) else {
            return Ok(None);
        };
        copy_preview_file(&src_for_copy, &dest)?;
        Ok(Some(dest))
    })
    .await
    .map_err(|e| e.to_string())??;

    let Some(dest) = dest else {
        return Ok(None);
    };
    let new_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    app.state::<crate::downloads::Downloads>()
        .record_finished(dest.clone());
    let still_current = app.state::<PreviewState>().finish_save(
        session_id,
        &src_path,
        is_temp,
        dest,
        new_name.clone(),
    );
    drop(lease);
    if still_current {
        let _ = window.window().set_title(&format!("Zeph — {new_name}"));
    }
    Ok(Some(SaveResult { name: new_name }))
}

/// Extract a previewed ZIP archive flat into a folder chosen by the user.
#[tauri::command]
pub async fn extract_preview_zip(
    window: Webview,
    app: AppHandle,
) -> Result<Option<ExtractResultView>, String> {
    ensure_preview_window(&window, &app)?;
    let (session, lease) = app
        .state::<PreviewState>()
        .acquire_current_session()
        .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?;
    let (session_id, zip_path) = (session.id, session.path);
    let app_clone = app.clone();
    let parent_win = window.window();
    let chosen_dir = tauri::async_runtime::spawn_blocking(move || {
        crate::window::pick_extract_folder_for_window(&app_clone, &parent_win)
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(dir) = chosen_dir else {
        return Ok(None);
    };
    let folder_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| dir.to_string_lossy().into_owned());
    let res =
        tauri::async_runtime::spawn_blocking(move || archive::extract_flat_to_dir(&zip_path, &dir))
            .await
            .map_err(|e| e.to_string())??;
    drop(lease);
    let count = res.extracted.len();
    let sample = res.extracted.into_iter().next();
    if let Some(sample) = sample {
        app.state::<crate::downloads::Downloads>()
            .record_finished(sample.clone());
        let state = app.state::<PreviewState>();
        let mut inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = inner.current.as_mut().filter(|s| s.id == session_id) {
            s.extracted_sample = Some(sample);
        }
    }
    Ok(Some(ExtractResultView {
        count,
        folder_name,
        skipped: res.skipped,
    }))
}

/// Open the previewed file in its default OS application.
#[tauri::command]
pub fn open_preview_external(window: Webview, app: AppHandle) -> Result<(), String> {
    ensure_preview_window(&window, &app)?;
    let path = {
        let state = app.state::<PreviewState>();
        let mut inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = inner
            .current
            .as_mut()
            .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?;
        if s.is_temp {
            s.keep_until_exit = true;
        }
        s.path.clone()
    };
    if crate::downloads::is_risky(&path) {
        crate::opener::reveal_file(&app, path);
        return Err(
            tr("Este tipo de arquivo não pode ser aberto diretamente; abrindo na pasta.")
                .into_owned(),
        );
    }
    crate::opener::open_file(&app, path);
    Ok(())
}

/// Reveal the saved or extracted file in the system file manager.
#[tauri::command]
pub fn reveal_preview_file(window: Webview, app: AppHandle) -> Result<(), String> {
    ensure_preview_window(&window, &app)?;
    let target = {
        let state = app.state::<PreviewState>();
        let inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = inner
            .current
            .as_ref()
            .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?;
        if let Some(sample) = &s.extracted_sample {
            sample.clone()
        } else if !s.is_temp {
            s.path.clone()
        } else {
            return Err(tr("Salve o arquivo antes de abrir a pasta.").into_owned());
        }
    };
    crate::opener::reveal_file(&app, target);
    Ok(())
}

/// Open an http/https/mailto link clicked inside a previewed Markdown or Word doc.
#[tauri::command]
pub fn open_preview_link(window: Webview, app: AppHandle, url: String) -> Result<(), String> {
    ensure_preview_window(&window, &app)?;
    let parsed: tauri::Url = url.parse().map_err(|_| "invalid url".to_string())?;
    if !crate::opener::is_openable_external(&parsed) {
        return Err("refused scheme".into());
    }
    crate::opener::open_url(&app, parsed);
    Ok(())
}

/// Close the preview window cleanly via Tauri (avoids WebView2 JS `window.close()`
/// tearing down the renderer while leaving a blank native HWND behind).
#[tauri::command]
pub fn close_preview(window: Webview, app: AppHandle) -> Result<(), String> {
    ensure_preview_window(&window, &app)?;
    let _ = window.window().close();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A command that is missing from build.rs is refused in every window, and the
    /// page may not show it: that is how Escape never closed the preview.
    #[test]
    fn every_command_has_a_permission() {
        let handler = include_str!("lib.rs")
            .split_once("generate_handler![")
            .and_then(|(_, rest)| rest.split_once(']'))
            .expect("the command list")
            .0;
        let names: Vec<_> = handler
            .lines()
            .filter_map(|l| l.trim().trim_end_matches(',').rsplit_once("::"))
            .map(|(_, name)| name)
            .collect();
        assert!(names.len() > 50, "{names:?}");
        let missing: Vec<_> = names
            .iter()
            .filter(|n| !include_str!("../build.rs").contains(&format!("\"{n}\"")))
            .collect();
        assert!(missing.is_empty(), "not in build.rs: {missing:?}");
    }

    #[test]
    fn arm_and_take_armed_are_one_shot() {
        let state = PreviewState::default();
        assert!(!state.take_armed("wa-default"));
        state.arm("wa-default");
        assert!(state.take_armed("wa-default"));
        assert!(!state.take_armed("wa-default"));
    }

    #[test]
    fn copy_preview_file_surfaces_io_errors() {
        let missing = std::env::temp_dir().join("zeph-missing-preview-src.bin");
        let dest = std::env::temp_dir().join("zeph-missing-preview-dest.bin");
        let _ = std::fs::remove_file(&missing);
        let _ = std::fs::remove_file(&dest);
        assert!(copy_preview_file(&missing, &dest).is_err());
    }

    #[test]
    fn start_session_keeps_in_use_staged_file_until_released() {
        let first = crate::downloads::stage_destination("first.txt");
        let second = crate::downloads::stage_destination("second.txt");
        std::fs::write(&first, b"first").unwrap();
        std::fs::write(&second, b"second").unwrap();

        let state = PreviewState::default();
        state.start_session(first.clone(), true);
        let (_, lease) = state.acquire_current_session().expect("first session");

        state.start_session(second.clone(), true);
        assert!(first.exists(), "in-use staged file must stay alive");
        assert!(second.exists(), "new staged file must exist");

        drop(lease);
        assert!(
            !first.exists(),
            "staged file should be discarded on release"
        );
        assert!(second.exists(), "active staged file must remain");

        crate::downloads::discard_staged(&second);
    }

    #[test]
    fn overlapping_leases_and_cleanup_current_wait_for_last_release() {
        let staged = crate::downloads::stage_destination("overlap.txt");
        std::fs::write(&staged, b"overlap").unwrap();

        let state = PreviewState::default();
        state.start_session(staged.clone(), true);
        let (_, lease1) = state.acquire_current_session().expect("lease 1");
        let (_, lease2) = state.acquire_current_session().expect("lease 2");

        state.cleanup_current();
        assert!(staged.exists(), "staged file must stay alive during leases");

        drop(lease1);
        assert!(
            staged.exists(),
            "staged file must stay alive until last lease drops"
        );

        drop(lease2);
        assert!(
            !staged.exists(),
            "staged file should be removed after last lease"
        );
    }

    #[test]
    fn finish_save_discards_old_staged_file_only_after_lease_release() {
        let staged = crate::downloads::stage_destination("save-src.txt");
        std::fs::write(&staged, b"saved content").unwrap();
        let dest =
            std::env::temp_dir().join(format!("zeph-preview-save-dest-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&dest);

        let state = PreviewState::default();
        let (session_id, _) = state.start_session(staged.clone(), true);
        let (_, lease1) = state.acquire_current_session().expect("lease 1");
        let (_, lease2) = state.acquire_current_session().expect("lease 2");

        copy_preview_file(&staged, &dest).unwrap();
        assert!(state.finish_save(session_id, &staged, true, dest.clone(), "saved.txt".into()));

        drop(lease1);
        assert!(
            staged.exists(),
            "staged file must stay alive for remaining lease"
        );
        assert!(dest.exists(), "saved destination must exist");

        drop(lease2);
        assert!(
            !staged.exists(),
            "staged file should be removed after last lease"
        );
        assert!(dest.exists(), "saved destination must remain");

        let _ = std::fs::remove_file(&dest);
    }

    #[test]
    fn extension_classification_covers_core_formats() {
        assert_eq!(classify_extension("DOCX"), FileKind::Docx);
        assert_eq!(classify_extension("xlsx"), FileKind::Xlsx);
        assert_eq!(classify_extension("pptx"), FileKind::Pptx);
        assert_eq!(classify_extension("md"), FileKind::Markdown);
        assert_eq!(classify_extension("svg"), FileKind::Image("image/svg+xml"));
        assert_eq!(classify_extension("exe"), FileKind::Unsupported);
    }
    /// Writes what the window would get for each file in a folder:
    /// `ZEPH_SAMPLES=<folder> cargo test -- --ignored sample_payloads`.
    #[test]
    #[ignore]
    fn sample_payloads() {
        let dir = PathBuf::from(std::env::var("ZEPH_SAMPLES").unwrap());
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().into_owned();
            let (Some(ext), true) = (path.extension(), path.is_file()) else {
                continue;
            };
            if ext == "payload" {
                continue;
            }
            let session = PreviewSession {
                id: 1,
                path: path.clone(),
                name: name.clone(),
                is_temp: true,
                keep_until_exit: false,
                extracted_sample: None,
            };
            let start = Instant::now();
            let payload = serde_json::to_vec(&build_payload(&session).unwrap()).unwrap();
            println!("{name}: {} KB, {:?}", payload.len() / 1024, start.elapsed());
            std::fs::write(dir.join(format!("{name}.payload")), payload).unwrap();
        }
    }
}
