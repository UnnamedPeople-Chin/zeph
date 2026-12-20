//! Sandboxed in-app file preview window and document/archive parsers.
//!
//! Files received in WhatsApp are parsed into safe, structured JSON payloads
//! (never raw HTML) and rendered inside a dedicated local Tauri window (`preview`).
//! Quick-Peek from chat holds the file only in staging storage and removes it
//! automatically when the preview closes unless the user saves or opens it.

use crate::archive::{self, ZipEntryInfo};
use crate::i18n::{tr, trf};
use quick_xml::escape::resolve_xml_entity;
use quick_xml::events::{BytesRef, BytesStart, Event};
use quick_xml::Reader;
use serde::Serialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Webview, WebviewUrl, WebviewWindowBuilder};

const MAX_IMAGE_BYTES: u64 = 30 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 50 * 1024 * 1024;
const MAX_AUDIO_BYTES: u64 = 50 * 1024 * 1024;
const MAX_VIDEO_BYTES: u64 = 80 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;
const MAX_DOCX_XML_BYTES: usize = 8 * 1024 * 1024;
const MAX_MEDIA_POOL_BYTES: usize = 10 * 1024 * 1024;
const MAX_OFFICE_POOL_BYTES: usize = 12 * 1024 * 1024;
const MAX_DOC_BLOCKS: usize = 1_500;
const MAX_DOCX_IMAGES: usize = 40;
const MAX_XLSX_SHEETS: usize = 20;
const MAX_XLSX_ROWS: usize = 500;
const MAX_XLSX_COLS: usize = 60;
const MAX_PPTX_SLIDES: usize = 60;
const MAX_CSV_ROWS: usize = 1_000;
const ARMED_TTL: Duration = Duration::from_secs(60);

#[derive(Default)]
pub struct PreviewState(Mutex<PreviewInner>);

#[derive(Default)]
struct PreviewInner {
    next_id: u64,
    current: Option<PreviewSession>,
    armed: HashMap<String, Instant>,
    temps_until_exit: Vec<PathBuf>,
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

    fn start_session(&self, path: PathBuf, is_temp: bool) -> (u64, String) {
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "preview".into());
        let mut discard = None;
        let mut inner = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(prev) = inner.current.take() {
            if prev.is_temp && prev.path != path {
                if prev.keep_until_exit {
                    inner.temps_until_exit.push(prev.path);
                } else {
                    discard = Some(prev.path);
                }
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
                if prev.keep_until_exit {
                    inner.temps_until_exit.push(prev.path);
                } else {
                    discard = Some(prev.path);
                }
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

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocInlineImage {
    pub data_url: String,
    pub alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_px: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocTabStop {
    pub pos_pt: f32,
    pub align: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocParagraph {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_left_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indent_first_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_before_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub space_after_pt: Option<f32>,
    #[serde(skip_serializing_if = "is_false")]
    pub border_bottom: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub border_bottom_double: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<DocTabStop>,
    pub runs: Vec<DocRun>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<DocInlineImage>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocTableCell {
    pub col_span: u16,
    pub row_span: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_pct: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<String>,
    pub paragraphs: Vec<DocParagraph>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocBlock {
    Heading {
        level: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        runs: Vec<DocRun>,
    },
    Paragraph {
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        indent_left_pt: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        indent_first_pt: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        space_before_pt: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        space_after_pt: Option<f32>,
        #[serde(skip_serializing_if = "is_false")]
        border_bottom: bool,
        #[serde(skip_serializing_if = "is_false")]
        border_bottom_double: bool,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        tabs: Vec<DocTabStop>,
        runs: Vec<DocRun>,
    },
    ListItem {
        ordered: bool,
        level: u8,
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        runs: Vec<DocRun>,
    },
    Table {
        bordered: bool,
        rows: Vec<Vec<DocTableCell>>,
    },
    Image {
        data_url: String,
        alt: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        width_px: Option<u32>,
    },
    Rule {
        #[serde(skip_serializing_if = "is_false")]
        double: bool,
    },
    PageBreak,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SheetData {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    pub truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SlideData {
    pub number: usize,
    pub paragraphs: Vec<String>,
    pub images: Vec<String>,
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
    Docx {
        #[serde(skip_serializing_if = "Vec::is_empty")]
        header: Vec<DocBlock>,
        blocks: Vec<DocBlock>,
        #[serde(skip_serializing_if = "Vec::is_empty")]
        footer: Vec<DocBlock>,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_font: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_size_pt: Option<f32>,
        #[serde(skip_serializing_if = "Option::is_none")]
        default_tab_stop_pt: Option<f32>,
        truncated: bool,
    },
    Xlsx {
        sheets: Vec<SheetData>,
    },
    Pptx {
        slides: Vec<SlideData>,
    },
    Markdown {
        text: String,
        truncated: bool,
    },
    Csv {
        delimiter: String,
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
        "docx" => FileKind::Docx,
        "xlsx" => FileKind::Xlsx,
        "pptx" => FileKind::Pptx,
        "md" | "markdown" => FileKind::Markdown,
        "csv" => FileKind::Csv(','),
        "tsv" => FileKind::Csv('\t'),
        "json" => FileKind::Text("json"),
        "xml" | "html" | "htm" => FileKind::Text("xml"),
        "yaml" | "yml" => FileKind::Text("yaml"),
        "toml" | "ini" | "cfg" | "conf" => FileKind::Text("ini"),
        "rs" => FileKind::Text("rust"),
        "js" | "mjs" | "cjs" | "jsx" => FileKind::Text("javascript"),
        "ts" | "tsx" => FileKind::Text("typescript"),
        "py" => FileKind::Text("python"),
        "go" => FileKind::Text("go"),
        "java" | "c" | "cpp" | "h" | "hpp" | "cs" => FileKind::Text("clike"),
        "css" | "scss" => FileKind::Text("css"),
        "sql" => FileKind::Text("sql"),
        "sh" | "bash" | "ps1" | "bat" => FileKind::Text("shell"),
        "txt" | "log" | "rtf" => FileKind::Text("plain"),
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
            let (bytes, truncated) = read_capped_bytes(&session.path, MAX_TEXT_BYTES)?;
            PreviewContent::Markdown {
                text: String::from_utf8_lossy(&bytes).into_owned(),
                truncated,
            }
        }
        FileKind::Csv(preferred) => {
            let (bytes, truncated) = read_capped_bytes(&session.path, MAX_TEXT_BYTES)?;
            let raw = String::from_utf8_lossy(&bytes).into_owned();
            let delimiter = if preferred == '\t' {
                '\t'
            } else {
                detect_csv_delimiter(&raw)
            };
            let rows = parse_csv(&raw, delimiter, MAX_CSV_ROWS);
            PreviewContent::Csv {
                delimiter: delimiter.to_string(),
                rows,
                raw,
                truncated,
            }
        }
        FileKind::Text(language) => {
            let (bytes, truncated) = read_capped_bytes(&session.path, MAX_TEXT_BYTES)?;
            PreviewContent::Text {
                text: String::from_utf8_lossy(&bytes).into_owned(),
                language: language.into(),
                truncated,
            }
        }
        FileKind::Docx => match parse_docx(&session.path) {
            Ok(doc) => PreviewContent::Docx {
                header: doc.header,
                blocks: doc.blocks,
                footer: doc.footer,
                default_font: doc.default_font,
                default_size_pt: doc.default_size_pt,
                default_tab_stop_pt: doc.default_tab_stop_pt,
                truncated: doc.truncated,
            },
            Err(e) => PreviewContent::Unsupported {
                reason: trf("Não foi possível ler o documento: {0}", &[&e]),
            },
        },
        FileKind::Xlsx => match parse_xlsx(&session.path) {
            Ok(sheets) => PreviewContent::Xlsx { sheets },
            Err(e) => PreviewContent::Unsupported {
                reason: trf("Não foi possível ler o documento: {0}", &[&e]),
            },
        },
        FileKind::Pptx => match parse_pptx(&session.path) {
            Ok(slides) => PreviewContent::Pptx { slides },
            Err(e) => PreviewContent::Unsupported {
                reason: trf("Não foi possível ler o documento: {0}", &[&e]),
            },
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

fn attr_value(e: &BytesStart<'_>, reader: &Reader<&[u8]>, wanted: &[&str]) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref();
        if wanted.iter().any(|w| key == w.as_bytes()) {
            if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                return Some(v.into_owned());
            }
        }
    }
    None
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

fn bool_prop_on(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> bool {
    match attr_local_value(e, reader, b"val") {
        Some(v) => !matches!(
            v.to_ascii_lowercase().as_str(),
            "0" | "false" | "off" | "none"
        ),
        None => true,
    }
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

fn push_run(runs: &mut Vec<DocRun>, next: DocRun) {
    if next.text.is_empty() {
        return;
    }
    if let Some(prev) = runs.last_mut() {
        if prev.bold == next.bold
            && prev.italic == next.italic
            && prev.underline == next.underline
            && prev.strike == next.strike
            && prev.code == next.code
            && prev.href == next.href
            && prev.size_pt == next.size_pt
            && prev.color == next.color
            && prev.font_family == next.font_family
        {
            prev.text.push_str(&next.text);
            return;
        }
    }
    runs.push(next);
}

#[derive(Default, Clone)]
struct RunStyle {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    code: bool,
    size_pt: Option<f32>,
    color: Option<String>,
    font_family: Option<String>,
}

fn sanitize_hex_color(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('#');
    if s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(format!("#{}", s.to_ascii_uppercase()))
    } else {
        None
    }
}

fn classify_font_family(name: &str) -> Option<&'static str> {
    let lower = name.trim().to_ascii_lowercase();
    if lower.is_empty() {
        return None;
    }
    if lower.contains("mono")
        || lower.contains("consolas")
        || lower.contains("courier")
        || lower.contains("fira code")
        || lower.contains("jetbrains")
    {
        Some("mono")
    } else if lower.contains("times")
        || lower.contains("georgia")
        || lower.contains("cambria")
        || lower.contains("garamond")
        || lower.contains("book antiqua")
        || lower.contains("palatino")
        || lower.contains("century")
        || lower.contains("serif")
    {
        Some("serif")
    } else if lower.contains("calibri")
        || lower.contains("arial")
        || lower.contains("segoe")
        || lower.contains("verdana")
        || lower.contains("helvetica")
        || lower.contains("tahoma")
        || lower.contains("roboto")
        || lower.contains("inter")
        || lower.contains("aptos")
        || lower.contains("sans")
    {
        Some("sans")
    } else {
        None
    }
}

fn parse_align_attr(val: &str) -> Option<String> {
    match val.to_ascii_lowercase().as_str() {
        "center" => Some("center".into()),
        "right" | "end" => Some("right".into()),
        "both" | "distribute" => Some("justify".into()),
        "left" | "start" => Some("left".into()),
        _ => None,
    }
}

fn twips_attr_pt(e: &BytesStart<'_>, reader: &Reader<&[u8]>, attr: &[u8]) -> Option<f32> {
    attr_local_value(e, reader, attr)
        .and_then(|v| v.trim().parse::<f32>().ok())
        .map(|tw| tw / 20.0)
}

fn half_pt_attr(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Option<f32> {
    attr_local_value(e, reader, b"val")
        .and_then(|v| v.trim().parse::<f32>().ok())
        .map(|hp| (hp / 2.0).clamp(6.0, 72.0))
}

fn rfonts_attr<'a>(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Option<&'a str> {
    for key in [b"ascii".as_slice(), b"hAnsi".as_slice(), b"cs".as_slice()] {
        if let Some(f) = attr_local_value(e, reader, key) {
            if let Some(cat) = classify_font_family(&f) {
                return Some(cat);
            }
        }
    }
    None
}

fn heading_level_from_style(style: &str) -> Option<u8> {
    let lower = style.to_ascii_lowercase();
    if lower == "title" {
        return Some(1);
    }
    if lower == "subtitle" {
        return Some(2);
    }
    for prefix in ["heading", "ttulo", "titulo"] {
        if let Some(rest) = lower.strip_prefix(prefix) {
            if let Ok(n) = rest.trim().parse::<u8>() {
                return Some(n.clamp(1, 6));
            }
        }
    }
    None
}

fn parse_tab_stop_elem(e: &BytesStart<'_>, reader: &Reader<&[u8]>) -> Option<DocTabStop> {
    let val = attr_local_value(e, reader, b"val")?
        .trim()
        .to_ascii_lowercase();
    let align = match val.as_str() {
        "left" | "start" => "left",
        "right" | "end" => "right",
        "center" => "center",
        "decimal" => "decimal",
        _ => return None,
    };
    let pos_pt = twips_attr_pt(e, reader, b"pos")?.clamp(6.0, 600.0);
    Some(DocTabStop {
        pos_pt,
        align: align.into(),
    })
}

fn sort_dedup_tabs(tabs: &mut Vec<DocTabStop>) {
    if tabs.len() <= 1 {
        return;
    }
    tabs.sort_by(|a, b| a.pos_pt.total_cmp(&b.pos_pt));
    let mut out: Vec<DocTabStop> = Vec::with_capacity(tabs.len());
    for ts in tabs.drain(..) {
        if let Some(last) = out.last_mut() {
            if (ts.pos_pt - last.pos_pt).abs() < 1.0 {
                *last = ts;
                continue;
            }
        }
        out.push(ts);
    }
    *tabs = out;
}

fn is_heavy_or_double_border(lower_val: &str, sz: u32) -> bool {
    sz >= 18
        || lower_val.contains("double")
        || lower_val.contains("triple")
        || lower_val.contains("thinthick")
        || lower_val.contains("thickthin")
}

#[derive(Default, Clone)]
struct ParaStyleDef {
    heading_level: Option<u8>,
    align: Option<String>,
    bold: Option<bool>,
    italic: Option<bool>,
    size_pt: Option<f32>,
    color: Option<String>,
    font_family: Option<String>,
    space_before_pt: Option<f32>,
    space_after_pt: Option<f32>,
    tabs: Vec<DocTabStop>,
    based_on: Option<String>,
}

#[derive(Default)]
struct DocxStyles {
    default_font: Option<String>,
    default_size_pt: Option<f32>,
    styles: HashMap<String, ParaStyleDef>,
}

impl DocxStyles {
    fn resolve(&self, style_id: &str) -> ParaStyleDef {
        let mut chain: Vec<&ParaStyleDef> = Vec::new();
        let mut cur_id = Some(style_id);
        let mut hops = 0usize;
        while let Some(id) = cur_id {
            if hops >= 6 {
                break;
            }
            let Some(def) = self.styles.get(id) else {
                break;
            };
            chain.push(def);
            cur_id = def.based_on.as_deref();
            hops += 1;
        }
        let mut out = ParaStyleDef::default();
        for def in chain.into_iter().rev() {
            if def.heading_level.is_some() {
                out.heading_level = def.heading_level;
            }
            if def.align.is_some() {
                out.align = def.align.clone();
            }
            if def.bold.is_some() {
                out.bold = def.bold;
            }
            if def.italic.is_some() {
                out.italic = def.italic;
            }
            if def.size_pt.is_some() {
                out.size_pt = def.size_pt;
            }
            if def.color.is_some() {
                out.color = def.color.clone();
            }
            if def.font_family.is_some() {
                out.font_family = def.font_family.clone();
            }
            if def.space_before_pt.is_some() {
                out.space_before_pt = def.space_before_pt;
            }
            if def.space_after_pt.is_some() {
                out.space_after_pt = def.space_after_pt;
            }
            if !def.tabs.is_empty() {
                out.tabs = def.tabs.clone();
            }
        }
        out
    }
}

fn apply_style_rpr_start(def: &mut ParaStyleDef, e: &BytesStart<'_>, reader: &Reader<&[u8]>) {
    match e.local_name().as_ref() {
        b"b" => def.bold = Some(bool_prop_on(e, reader)),
        b"i" => def.italic = Some(bool_prop_on(e, reader)),
        b"sz" => {
            if let Some(pt) = half_pt_attr(e, reader) {
                def.size_pt = Some(pt);
            }
        }
        b"color" => {
            if let Some(v) = attr_local_value(e, reader, b"val") {
                if let Some(hex) = sanitize_hex_color(&v) {
                    def.color = Some(hex);
                }
            }
        }
        b"rFonts" => {
            if let Some(cat) = rfonts_attr(e, reader) {
                def.font_family = Some(cat.into());
            }
        }
        _ => {}
    }
}

fn parse_docx_styles(xml_bytes: &[u8]) -> DocxStyles {
    let mut out = DocxStyles::default();
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return out;
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut in_doc_defaults = false;
    let mut in_rpr_default = false;
    let mut cur_style: Option<(String, ParaStyleDef)> = None;
    let mut in_ppr = false;
    let mut in_tabs = false;
    let mut in_rpr = false;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"docDefaults" => in_doc_defaults = true,
                b"rPrDefault" if in_doc_defaults => in_rpr_default = true,
                b"style" => {
                    let kind = attr_local_value(e, &reader, b"type").unwrap_or_default();
                    if kind.is_empty() || kind.eq_ignore_ascii_case("paragraph") {
                        if let Some(id) = attr_local_value(e, &reader, b"styleId") {
                            let def = ParaStyleDef {
                                heading_level: heading_level_from_style(&id),
                                ..Default::default()
                            };
                            cur_style = Some((id, def));
                        }
                    }
                }
                b"name" if cur_style.is_some() => {
                    if let (Some(v), Some((_, def))) =
                        (attr_local_value(e, &reader, b"val"), cur_style.as_mut())
                    {
                        if def.heading_level.is_none() {
                            def.heading_level = heading_level_from_style(&v);
                        }
                    }
                }
                b"basedOn" if cur_style.is_some() => {
                    if let (Some(v), Some((_, def))) =
                        (attr_local_value(e, &reader, b"val"), cur_style.as_mut())
                    {
                        def.based_on = Some(v);
                    }
                }
                b"pPr" if cur_style.is_some() => in_ppr = true,
                b"tabs" if in_ppr => in_tabs = true,
                b"tab" if in_ppr && in_tabs => {
                    if let Some((_, def)) = cur_style.as_mut() {
                        if let Some(ts) = parse_tab_stop_elem(e, &reader) {
                            def.tabs.push(ts);
                        }
                    }
                }
                b"rPr" if in_rpr_default || cur_style.is_some() => in_rpr = true,
                _ => {}
            },
            Ok(Event::Empty(ref e)) => {
                if in_doc_defaults && in_rpr_default && in_rpr {
                    match e.local_name().as_ref() {
                        b"sz" if out.default_size_pt.is_none() => {
                            out.default_size_pt = half_pt_attr(e, &reader);
                        }
                        b"rFonts" if out.default_font.is_none() => {
                            out.default_font = rfonts_attr(e, &reader).map(str::to_string);
                        }
                        _ => {}
                    }
                } else if let Some((_, def)) = cur_style.as_mut() {
                    match e.local_name().as_ref() {
                        b"name" if def.heading_level.is_none() => {
                            if let Some(v) = attr_local_value(e, &reader, b"val") {
                                def.heading_level = heading_level_from_style(&v);
                            }
                        }
                        b"basedOn" => {
                            if let Some(v) = attr_local_value(e, &reader, b"val") {
                                def.based_on = Some(v);
                            }
                        }
                        b"outlineLvl" if in_ppr && def.heading_level.is_none() => {
                            if let Some(n) = attr_local_value(e, &reader, b"val")
                                .and_then(|v| v.trim().parse::<u8>().ok())
                            {
                                if n < 6 {
                                    def.heading_level = Some(n + 1);
                                }
                            }
                        }
                        b"jc" if in_ppr => {
                            if let Some(v) = attr_local_value(e, &reader, b"val") {
                                def.align = parse_align_attr(&v);
                            }
                        }
                        b"spacing" if in_ppr => {
                            if let Some(pt) = twips_attr_pt(e, &reader, b"before") {
                                def.space_before_pt = Some(pt.clamp(0.0, 48.0));
                            }
                            if let Some(pt) = twips_attr_pt(e, &reader, b"after") {
                                def.space_after_pt = Some(pt.clamp(0.0, 48.0));
                            }
                        }
                        b"tab" if in_ppr && in_tabs => {
                            if let Some(ts) = parse_tab_stop_elem(e, &reader) {
                                def.tabs.push(ts);
                            }
                        }
                        _ if in_rpr => apply_style_rpr_start(def, e, &reader),
                        _ => {}
                    }
                }
            }
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"rPr" => in_rpr = false,
                b"tabs" => in_tabs = false,
                b"pPr" => {
                    in_ppr = false;
                    in_tabs = false;
                }
                b"rPrDefault" => {
                    in_rpr_default = false;
                    in_rpr = false;
                }
                b"docDefaults" => {
                    in_doc_defaults = false;
                    in_rpr_default = false;
                    in_rpr = false;
                }
                b"style" => {
                    if let Some((id, mut def)) = cur_style.take() {
                        sort_dedup_tabs(&mut def.tabs);
                        out.styles.insert(id, def);
                    }
                    in_ppr = false;
                    in_tabs = false;
                    in_rpr = false;
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    if out.default_font.is_none() || out.default_size_pt.is_none() {
        let normal = out.resolve("Normal");
        if out.default_font.is_none() {
            out.default_font = normal.font_family;
        }
        if out.default_size_pt.is_none() {
            out.default_size_pt = normal.size_pt;
        }
    }
    out
}

fn parse_docx_default_tab_stop(xml_bytes: &[u8]) -> Option<f32> {
    let xml = std::str::from_utf8(xml_bytes).ok()?;
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if e.local_name().as_ref() == b"defaultTabStop" =>
            {
                if let Some(pt) = twips_attr_pt(e, &reader, b"val") {
                    return Some(pt.clamp(12.0, 144.0));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    None
}

fn is_ordered_num_fmt(fmt: &str) -> bool {
    !matches!(
        fmt.trim().to_ascii_lowercase().as_str(),
        "bullet" | "none" | ""
    )
}

fn parse_docx_numbering(xml_bytes: &[u8]) -> HashMap<String, bool> {
    let mut out = HashMap::new();
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return out;
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut abstract_fmt: HashMap<String, bool> = HashMap::new();
    let mut num_to_abstract: HashMap<String, String> = HashMap::new();
    let mut cur_abstract: Option<String> = None;
    let mut cur_ilvl0 = false;
    let mut cur_num: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"abstractNum" => {
                    cur_abstract = attr_local_value(e, &reader, b"abstractNumId");
                }
                b"lvl" if cur_abstract.is_some() => {
                    cur_ilvl0 = attr_local_value(e, &reader, b"ilvl").as_deref() == Some("0");
                }
                b"num" => {
                    cur_num = attr_local_value(e, &reader, b"numId");
                }
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                b"numFmt" if cur_abstract.is_some() => {
                    if let (Some(id), Some(fmt)) =
                        (cur_abstract.as_ref(), attr_local_value(e, &reader, b"val"))
                    {
                        if cur_ilvl0 || !abstract_fmt.contains_key(id) {
                            abstract_fmt.insert(id.clone(), is_ordered_num_fmt(&fmt));
                        }
                    }
                }
                b"abstractNumId" if cur_num.is_some() => {
                    if let (Some(num_id), Some(abs_id)) =
                        (cur_num.as_ref(), attr_local_value(e, &reader, b"val"))
                    {
                        num_to_abstract.insert(num_id.clone(), abs_id);
                    }
                }
                _ => {}
            },
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"lvl" => cur_ilvl0 = false,
                b"abstractNum" => {
                    cur_abstract = None;
                    cur_ilvl0 = false;
                }
                b"num" => cur_num = None,
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    for (num_id, abs_id) in num_to_abstract {
        if let Some(&ordered) = abstract_fmt.get(&abs_id) {
            out.insert(num_id, ordered);
        }
    }
    out
}

fn extract_header_footer_rids(xml_bytes: &[u8]) -> (Option<String>, Option<String>) {
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return (None, None);
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut hdr_def: Option<String> = None;
    let mut hdr_first: Option<String> = None;
    let mut ftr_def: Option<String> = None;
    let mut ftr_first: Option<String> = None;

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                b"headerReference" => {
                    let kind = attr_local_value(e, &reader, b"type").unwrap_or_default();
                    if let Some(id) = attr_value(e, &reader, &["r:id", "id"]) {
                        if kind == "first" && hdr_first.is_none() {
                            hdr_first = Some(id);
                        } else if kind != "even" && hdr_def.is_none() {
                            hdr_def = Some(id);
                        }
                    }
                }
                b"footerReference" => {
                    let kind = attr_local_value(e, &reader, b"type").unwrap_or_default();
                    if let Some(id) = attr_value(e, &reader, &["r:id", "id"]) {
                        if kind == "first" && ftr_first.is_none() {
                            ftr_first = Some(id);
                        } else if kind != "even" && ftr_def.is_none() {
                            ftr_def = Some(id);
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (hdr_def.or(hdr_first), ftr_def.or(ftr_first))
}

fn part_dir_and_rels(part_path: &str) -> (&str, String) {
    match part_path.rsplit_once('/') {
        Some((dir, file)) => (dir, format!("{dir}/_rels/{file}.rels")),
        None => ("", format!("_rels/{part_path}.rels")),
    }
}

#[derive(Default)]
struct ParaBuf {
    heading: Option<u8>,
    is_list: bool,
    ordered_list: bool,
    list_level: u8,
    align: Option<String>,
    indent_left_pt: Option<f32>,
    indent_first_pt: Option<f32>,
    space_before_pt: Option<f32>,
    space_after_pt: Option<f32>,
    border_bottom: bool,
    border_bottom_double: bool,
    has_page_break: bool,
    tabs: Vec<DocTabStop>,
    base_run_style: RunStyle,
    runs: Vec<DocRun>,
    images: Vec<DocInlineImage>,
    nested_blocks: Vec<DocBlock>,
    in_p_pr: bool,
    in_p_bdr: bool,
    in_tabs: bool,
    in_r: bool,
    in_r_pr: bool,
    in_t: bool,
    run_style: RunStyle,
    href: Option<String>,
    pending_img_width_px: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum VMerge {
    None,
    Restart,
    Continue,
}

struct RawCell {
    col_span: u16,
    v_merge: VMerge,
    width_dxa: Option<f32>,
    width_pct: Option<f32>,
    bg: Option<String>,
    valign: Option<String>,
    paragraphs: Vec<DocParagraph>,
}

impl Default for RawCell {
    fn default() -> Self {
        Self {
            col_span: 1,
            v_merge: VMerge::None,
            width_dxa: None,
            width_pct: None,
            bg: None,
            valign: None,
            paragraphs: Vec::new(),
        }
    }
}

#[derive(Default)]
struct RawTable {
    grid_cols: Vec<f32>,
    rows: Vec<Vec<RawCell>>,
    cur_row: Vec<RawCell>,
    cur_cell: RawCell,
    in_cell: bool,
    tbl_style: String,
    has_non_bottom_border_on: bool,
    has_bottom_border_on: bool,
    bottom_border_double: bool,
    has_explicit_border_off: bool,
    in_tbl_pr: bool,
    in_tbl_borders: bool,
    in_tc_pr: bool,
    in_tc_borders: bool,
}

struct DocxCtx<'a> {
    rels: &'a Rels,
    media_urls: &'a HashMap<String, String>,
    styles: &'a DocxStyles,
    numbering: &'a HashMap<String, bool>,
}

struct DocxDocument {
    header: Vec<DocBlock>,
    blocks: Vec<DocBlock>,
    footer: Vec<DocBlock>,
    default_font: Option<String>,
    default_size_pt: Option<f32>,
    default_tab_stop_pt: Option<f32>,
    truncated: bool,
}

fn finalize_table(table: RawTable) -> (Option<DocBlock>, Option<DocBlock>) {
    let mut grid_total: f32 = table.grid_cols.iter().sum();
    if grid_total <= 0.0 {
        if let Some(first) = table.rows.first() {
            grid_total = first.iter().filter_map(|c| c.width_dxa).sum();
        }
    }

    let mut built_rows: Vec<Vec<Option<DocTableCell>>> = Vec::with_capacity(table.rows.len());
    let mut active_v: HashMap<usize, (usize, usize)> = HashMap::new();

    for raw_row in table.rows {
        let row_idx = built_rows.len();
        let mut row_cells: Vec<Option<DocTableCell>> = Vec::new();
        let mut col_cursor: usize = 0;
        let mut incremented_this_row: Vec<(usize, usize)> = Vec::new();

        for raw in raw_row {
            let cspan = raw.col_span.max(1) as usize;
            let width_pct = raw.width_pct.or_else(|| {
                let w_dxa = raw.width_dxa.or_else(|| {
                    let slice_end = (col_cursor + cspan).min(table.grid_cols.len());
                    if col_cursor < slice_end {
                        Some(table.grid_cols[col_cursor..slice_end].iter().sum())
                    } else {
                        None
                    }
                })?;
                if grid_total > 0.0 && w_dxa > 0.0 {
                    Some(((w_dxa / grid_total) * 100.0).clamp(2.0, 100.0))
                } else {
                    None
                }
            });

            match raw.v_merge {
                VMerge::Continue => {
                    if let Some(&anchor) = active_v.get(&col_cursor) {
                        if !incremented_this_row.contains(&anchor) {
                            if let Some(Some(cell)) = built_rows
                                .get_mut(anchor.0)
                                .and_then(|r| r.get_mut(anchor.1))
                            {
                                cell.row_span = cell.row_span.saturating_add(1);
                            }
                            incremented_this_row.push(anchor);
                        }
                        col_cursor += cspan;
                        continue;
                    }
                    row_cells.push(Some(DocTableCell {
                        col_span: raw.col_span.max(1),
                        row_span: 1,
                        width_pct,
                        bg: raw.bg,
                        valign: raw.valign,
                        paragraphs: raw.paragraphs,
                    }));
                    for c in col_cursor..col_cursor + cspan {
                        active_v.remove(&c);
                    }
                }
                VMerge::Restart => {
                    let cell_idx = row_cells.len();
                    row_cells.push(Some(DocTableCell {
                        col_span: raw.col_span.max(1),
                        row_span: 1,
                        width_pct,
                        bg: raw.bg,
                        valign: raw.valign,
                        paragraphs: raw.paragraphs,
                    }));
                    for c in col_cursor..col_cursor + cspan {
                        active_v.insert(c, (row_idx, cell_idx));
                    }
                }
                VMerge::None => {
                    row_cells.push(Some(DocTableCell {
                        col_span: raw.col_span.max(1),
                        row_span: 1,
                        width_pct,
                        bg: raw.bg,
                        valign: raw.valign,
                        paragraphs: raw.paragraphs,
                    }));
                    for c in col_cursor..col_cursor + cspan {
                        active_v.remove(&c);
                    }
                }
            }
            col_cursor += cspan;
        }
        if !row_cells.is_empty() {
            built_rows.push(row_cells);
        }
    }

    let rows: Vec<Vec<DocTableCell>> = built_rows
        .into_iter()
        .map(|r| r.into_iter().flatten().collect())
        .filter(|r: &Vec<DocTableCell>| !r.is_empty())
        .collect();
    if rows.is_empty() {
        return (None, None);
    }
    let is_grid_style = table.tbl_style.to_ascii_lowercase().contains("grid");
    let bottom_only_rule = !table.has_non_bottom_border_on
        && table.has_bottom_border_on
        && (table.has_explicit_border_off || !is_grid_style);
    let bordered =
        table.has_non_bottom_border_on || (!table.has_explicit_border_off && is_grid_style);
    let extra_rule = if bottom_only_rule {
        Some(DocBlock::Rule {
            double: table.bottom_border_double,
        })
    } else {
        None
    };
    (Some(DocBlock::Table { bordered, rows }), extra_rule)
}

fn push_text_run(p: &mut ParaBuf, text: String) {
    let rs = &p.run_style;
    push_run(
        &mut p.runs,
        DocRun {
            text,
            bold: rs.bold,
            italic: rs.italic,
            underline: rs.underline,
            strike: rs.strike,
            code: rs.code,
            href: p.href.clone(),
            size_pt: rs.size_pt,
            color: rs.color.clone(),
            font_family: rs.font_family.clone(),
        },
    );
}

fn normalize_align_for_block(align: Option<String>) -> Option<String> {
    align.filter(|a| a != "left")
}

fn apply_para_ppr_attr(
    p: &mut ParaBuf,
    e: &BytesStart<'_>,
    reader: &Reader<&[u8]>,
    ctx: &DocxCtx<'_>,
) {
    match e.local_name().as_ref() {
        b"pStyle" => {
            if let Some(v) = attr_local_value(e, reader, b"val") {
                let resolved = ctx.styles.resolve(&v);
                if p.heading.is_none() {
                    p.heading = resolved
                        .heading_level
                        .or_else(|| heading_level_from_style(&v));
                }
                if p.align.is_none() {
                    p.align = resolved.align;
                }
                if p.space_before_pt.is_none() {
                    p.space_before_pt = resolved.space_before_pt;
                }
                if p.space_after_pt.is_none() {
                    p.space_after_pt = resolved.space_after_pt;
                }
                if let Some(b) = resolved.bold {
                    p.base_run_style.bold = b;
                }
                if let Some(it) = resolved.italic {
                    p.base_run_style.italic = it;
                }
                if resolved.size_pt.is_some() {
                    p.base_run_style.size_pt = resolved.size_pt;
                }
                if resolved.color.is_some() {
                    p.base_run_style.color = resolved.color;
                }
                if resolved.font_family.is_some() {
                    p.base_run_style.font_family = resolved.font_family;
                }
                if p.tabs.is_empty() && !resolved.tabs.is_empty() {
                    p.tabs = resolved.tabs;
                }
            }
        }
        b"outlineLvl" if p.heading.is_none() => {
            if let Some(n) =
                attr_local_value(e, reader, b"val").and_then(|v| v.trim().parse::<u8>().ok())
            {
                if n < 6 {
                    p.heading = Some(n + 1);
                }
            }
        }
        b"numPr" => p.is_list = true,
        b"ilvl" => {
            if let Some(v) = attr_local_value(e, reader, b"val") {
                p.list_level = v.parse::<u8>().unwrap_or(0).min(5);
            }
        }
        b"numId" => {
            if let Some(id) = attr_local_value(e, reader, b"val") {
                if id == "0" {
                    p.is_list = false;
                } else {
                    p.is_list = true;
                    p.ordered_list = ctx.numbering.get(&id).copied().unwrap_or(false);
                }
            }
        }
        b"jc" => {
            if let Some(v) = attr_local_value(e, reader, b"val") {
                if let Some(a) = parse_align_attr(&v) {
                    p.align = Some(a);
                }
            }
        }
        b"ind" => {
            let left =
                twips_attr_pt(e, reader, b"left").or_else(|| twips_attr_pt(e, reader, b"start"));
            if let Some(pt) = left {
                let c = pt.clamp(0.0, 180.0);
                if c >= 1.0 {
                    p.indent_left_pt = Some(c);
                }
            }
            if let Some(pt) = twips_attr_pt(e, reader, b"firstLine") {
                let c = pt.clamp(0.0, 108.0);
                if c >= 1.0 {
                    p.indent_first_pt = Some(c);
                }
            } else if let Some(pt) = twips_attr_pt(e, reader, b"hanging") {
                let c = pt.clamp(0.0, 72.0);
                if c >= 1.0 {
                    p.indent_first_pt = Some(-c);
                }
            }
        }
        b"spacing" => {
            if let Some(pt) = twips_attr_pt(e, reader, b"before") {
                let c = pt.clamp(0.0, 48.0);
                if c >= 0.5 {
                    p.space_before_pt = Some(c);
                }
            }
            if let Some(pt) = twips_attr_pt(e, reader, b"after") {
                let c = pt.clamp(0.0, 48.0);
                if c >= 0.5 {
                    p.space_after_pt = Some(c);
                }
            }
        }
        _ => {}
    }
}

fn apply_run_rpr_attr(style: &mut RunStyle, e: &BytesStart<'_>, reader: &Reader<&[u8]>) {
    match e.local_name().as_ref() {
        b"b" => style.bold = bool_prop_on(e, reader),
        b"i" => style.italic = bool_prop_on(e, reader),
        b"u" => style.underline = bool_prop_on(e, reader),
        b"strike" | b"dstrike" => style.strike = bool_prop_on(e, reader),
        b"sz" => {
            if let Some(pt) = half_pt_attr(e, reader) {
                style.size_pt = Some(pt);
            }
        }
        b"color" => {
            if let Some(v) = attr_local_value(e, reader, b"val") {
                if let Some(hex) = sanitize_hex_color(&v) {
                    style.color = Some(hex);
                }
            }
        }
        b"rFonts" => {
            if let Some(cat) = rfonts_attr(e, reader) {
                style.font_family = Some(cat.into());
                if cat == "mono" {
                    style.code = true;
                }
            }
        }
        _ => {}
    }
}

fn emit_body_paragraph(mut p: ParaBuf, blocks: &mut Vec<DocBlock>, consecutive_empty: &mut u8) {
    let align = normalize_align_for_block(p.align);
    let emitted_image = !p.images.is_empty();
    sort_dedup_tabs(&mut p.tabs);
    for img in p.images {
        blocks.push(DocBlock::Image {
            data_url: img.data_url,
            alt: img.alt,
            align: align.clone(),
            width_px: img.width_px,
        });
        *consecutive_empty = 0;
    }
    if !p.runs.is_empty() {
        if let Some(level) = p.heading {
            blocks.push(DocBlock::Heading {
                level,
                align,
                runs: p.runs,
            });
        } else if p.is_list {
            blocks.push(DocBlock::ListItem {
                ordered: p.ordered_list,
                level: p.list_level,
                align,
                runs: p.runs,
            });
        } else {
            blocks.push(DocBlock::Paragraph {
                align,
                indent_left_pt: p.indent_left_pt,
                indent_first_pt: p.indent_first_pt,
                space_before_pt: p.space_before_pt,
                space_after_pt: p.space_after_pt,
                border_bottom: p.border_bottom,
                border_bottom_double: p.border_bottom_double,
                tabs: p.tabs,
                runs: p.runs,
            });
        }
        *consecutive_empty = 0;
    } else if p.border_bottom {
        blocks.push(DocBlock::Rule {
            double: p.border_bottom_double,
        });
        *consecutive_empty = 0;
    } else if !emitted_image
        && !blocks.is_empty()
        && *consecutive_empty < 3
        && !matches!(
            blocks.last(),
            Some(DocBlock::Rule { .. } | DocBlock::PageBreak)
        )
    {
        blocks.push(DocBlock::Paragraph {
            align: None,
            indent_left_pt: None,
            indent_first_pt: None,
            space_before_pt: None,
            space_after_pt: p.space_after_pt,
            border_bottom: false,
            border_bottom_double: false,
            tabs: Vec::new(),
            runs: Vec::new(),
        });
        *consecutive_empty += 1;
    }

    for nested in p.nested_blocks {
        blocks.push(nested);
        *consecutive_empty = 0;
    }
    if p.has_page_break {
        blocks.push(DocBlock::PageBreak);
        *consecutive_empty = 0;
    }
}

fn parse_docx_part(
    xml: &str,
    ctx: &DocxCtx<'_>,
    max_blocks: usize,
) -> Result<(Vec<DocBlock>, bool), String> {
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut blocks: Vec<DocBlock> = Vec::new();
    let mut truncated = false;
    let mut skip_depth: usize = 0;
    let mut consecutive_empty: u8 = 0;

    let mut para_stack: Vec<ParaBuf> = Vec::new();
    let mut table_depth: usize = 0;
    let mut cur_table = RawTable::default();

    loop {
        if blocks.len() >= max_blocks {
            truncated = true;
            break;
        }
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                if skip_depth > 0 {
                    skip_depth += 1;
                    buf.clear();
                    continue;
                }
                let local = e.local_name();
                if matches!(
                    local.as_ref(),
                    b"Fallback" | b"del" | b"moveFrom" | b"instrText" | b"delText" | b"proofErr"
                ) {
                    skip_depth = 1;
                    buf.clear();
                    continue;
                }
                match local.as_ref() {
                    b"tbl" => {
                        table_depth += 1;
                        if table_depth == 1 {
                            cur_table = RawTable::default();
                        }
                    }
                    b"tblPr" if table_depth == 1 && !cur_table.in_cell => {
                        cur_table.in_tbl_pr = true;
                    }
                    b"tblBorders" if table_depth == 1 && cur_table.in_tbl_pr => {
                        cur_table.in_tbl_borders = true;
                    }
                    b"tr" if table_depth == 1 => cur_table.cur_row.clear(),
                    b"tc" if table_depth == 1 => {
                        cur_table.cur_cell = RawCell::default();
                        cur_table.in_cell = true;
                    }
                    b"tcPr" if table_depth == 1 && cur_table.in_cell => {
                        cur_table.in_tc_pr = true;
                    }
                    b"tcBorders" if table_depth == 1 && cur_table.in_tc_pr => {
                        cur_table.in_tc_borders = true;
                    }
                    b"vMerge" if table_depth == 1 && cur_table.in_tc_pr => {
                        cur_table.cur_cell.v_merge = match attr_local_value(e, &reader, b"val") {
                            Some(v) if v.eq_ignore_ascii_case("restart") => VMerge::Restart,
                            _ => VMerge::Continue,
                        };
                    }
                    b"p" => para_stack.push(ParaBuf::default()),
                    b"pPr" if !para_stack.is_empty() => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_p_pr = true;
                        }
                    }
                    b"pBdr" if para_stack.last().is_some_and(|p| p.in_p_pr) => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_p_bdr = true;
                        }
                    }
                    b"tabs" if para_stack.last().is_some_and(|p| p.in_p_pr) => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_tabs = true;
                        }
                    }
                    b"tab" if para_stack.last().is_some_and(|p| p.in_p_pr && p.in_tabs) => {
                        if let Some(p) = para_stack.last_mut() {
                            if let Some(ts) = parse_tab_stop_elem(e, &reader) {
                                p.tabs.push(ts);
                            }
                        }
                    }
                    b"hyperlink" if !para_stack.is_empty() => {
                        if let Some(id) = attr_value(e, &reader, &["r:id", "id"]) {
                            if let Some(p) = para_stack.last_mut() {
                                p.href = ctx.rels.links.get(&id).cloned();
                            }
                        }
                    }
                    b"r" if !para_stack.is_empty() => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_r = true;
                            p.run_style = p.base_run_style.clone();
                        }
                    }
                    b"rPr" if para_stack.last().is_some_and(|p| p.in_r) => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_r_pr = true;
                        }
                    }
                    b"t" if para_stack.last().is_some_and(|p| p.in_r) => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_t = true;
                        }
                    }
                    b"drawing" | b"pict" if !para_stack.is_empty() => {
                        if let Some(p) = para_stack.last_mut() {
                            p.pending_img_width_px = None;
                        }
                    }
                    b"extent" if !para_stack.is_empty() => {
                        if let Some(cx) = attr_local_value(e, &reader, b"cx")
                            .and_then(|v| v.trim().parse::<f64>().ok())
                        {
                            let px = ((cx / 9525.0).round() as u32).clamp(24, 720);
                            if let Some(p) = para_stack.last_mut() {
                                p.pending_img_width_px = Some(px);
                            }
                        }
                    }
                    b"blip" | b"imagedata" if !para_stack.is_empty() => {
                        if let Some(id) = attr_value(
                            e,
                            &reader,
                            &["r:embed", "embed", "r:link", "r:id", "id", "o:relid"],
                        ) {
                            if let Some(url) = ctx
                                .rels
                                .images
                                .get(&id)
                                .and_then(|path| ctx.media_urls.get(path))
                            {
                                if let Some(p) = para_stack.last_mut() {
                                    p.images.push(DocInlineImage {
                                        data_url: url.clone(),
                                        alt: String::new(),
                                        width_px: p.pending_img_width_px.take(),
                                    });
                                }
                            }
                        }
                    }
                    _ => {
                        if let Some(p) = para_stack.last_mut() {
                            if p.in_r_pr {
                                apply_run_rpr_attr(&mut p.run_style, e, &reader);
                            } else if p.in_p_pr {
                                apply_para_ppr_attr(p, e, &reader, ctx);
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                if skip_depth > 0 {
                    buf.clear();
                    continue;
                }
                let local = e.local_name();
                if table_depth == 1 && !cur_table.in_cell {
                    match local.as_ref() {
                        b"gridCol" => {
                            if let Some(w) = attr_local_value(e, &reader, b"w")
                                .and_then(|v| v.trim().parse::<f32>().ok())
                            {
                                cur_table.grid_cols.push(w);
                            }
                        }
                        b"tblStyle" if cur_table.in_tbl_pr => {
                            if let Some(v) = attr_local_value(e, &reader, b"val") {
                                cur_table.tbl_style = v;
                            }
                        }
                        b"top" | b"left" | b"right" | b"insideH" | b"insideV"
                            if cur_table.in_tbl_borders =>
                        {
                            let val = attr_local_value(e, &reader, b"val").unwrap_or_default();
                            if matches!(val.to_ascii_lowercase().as_str(), "none" | "nil") {
                                cur_table.has_explicit_border_off = true;
                            } else {
                                cur_table.has_non_bottom_border_on = true;
                            }
                        }
                        b"bottom" if cur_table.in_tbl_borders => {
                            let val = attr_local_value(e, &reader, b"val").unwrap_or_default();
                            let lower = val.to_ascii_lowercase();
                            if matches!(lower.as_str(), "none" | "nil") {
                                cur_table.has_explicit_border_off = true;
                            } else {
                                cur_table.has_bottom_border_on = true;
                                let sz = attr_local_value(e, &reader, b"sz")
                                    .and_then(|v| v.trim().parse::<u32>().ok())
                                    .unwrap_or(0);
                                if is_heavy_or_double_border(&lower, sz) {
                                    cur_table.bottom_border_double = true;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if table_depth == 1 && cur_table.in_tc_pr {
                    match local.as_ref() {
                        b"gridSpan" => {
                            if let Some(n) = attr_local_value(e, &reader, b"val")
                                .and_then(|v| v.trim().parse::<u16>().ok())
                            {
                                cur_table.cur_cell.col_span = n.max(1);
                            }
                        }
                        b"vMerge" => {
                            cur_table.cur_cell.v_merge = match attr_local_value(e, &reader, b"val")
                            {
                                Some(v) if v.eq_ignore_ascii_case("restart") => VMerge::Restart,
                                _ => VMerge::Continue,
                            };
                        }
                        b"tcW" if !cur_table.in_tc_borders => {
                            let kind = attr_local_value(e, &reader, b"type").unwrap_or_default();
                            if let Some(w) = attr_local_value(e, &reader, b"w")
                                .and_then(|v| v.trim().parse::<f32>().ok())
                            {
                                if kind.eq_ignore_ascii_case("pct") {
                                    cur_table.cur_cell.width_pct =
                                        Some((w / 50.0).clamp(2.0, 100.0));
                                } else if (kind.is_empty() || kind.eq_ignore_ascii_case("dxa"))
                                    && w > 0.0
                                {
                                    cur_table.cur_cell.width_dxa = Some(w);
                                }
                            }
                        }
                        b"shd" => {
                            if let Some(fill) = attr_local_value(e, &reader, b"fill") {
                                if let Some(hex) = sanitize_hex_color(&fill) {
                                    if hex != "#FFFFFF" {
                                        cur_table.cur_cell.bg = Some(hex);
                                    }
                                }
                            }
                        }
                        b"vAlign" => {
                            if let Some(v) = attr_local_value(e, &reader, b"val") {
                                let lower = v.to_ascii_lowercase();
                                if matches!(lower.as_str(), "top" | "center" | "bottom") {
                                    cur_table.cur_cell.valign = Some(lower);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if let Some(p) = para_stack.last_mut() {
                    match local.as_ref() {
                        b"bottom" if p.in_p_bdr => {
                            let val = attr_local_value(e, &reader, b"val").unwrap_or_default();
                            let lower = val.to_ascii_lowercase();
                            if !matches!(lower.as_str(), "none" | "nil") {
                                p.border_bottom = true;
                                let sz = attr_local_value(e, &reader, b"sz")
                                    .and_then(|v| v.trim().parse::<u32>().ok())
                                    .unwrap_or(0);
                                if is_heavy_or_double_border(&lower, sz) {
                                    p.border_bottom_double = true;
                                }
                            }
                        }
                        b"tab" if p.in_p_pr && p.in_tabs => {
                            if let Some(ts) = parse_tab_stop_elem(e, &reader) {
                                p.tabs.push(ts);
                            }
                        }
                        b"tab" if p.in_r => push_text_run(p, "\t".into()),
                        b"br" | b"cr" if p.in_r => {
                            if attr_local_value(e, &reader, b"type").as_deref() == Some("page") {
                                p.has_page_break = true;
                            } else {
                                push_text_run(p, "\n".into());
                            }
                        }
                        b"extent" => {
                            if let Some(cx) = attr_local_value(e, &reader, b"cx")
                                .and_then(|v| v.trim().parse::<f64>().ok())
                            {
                                let px = ((cx / 9525.0).round() as u32).clamp(24, 720);
                                p.pending_img_width_px = Some(px);
                            }
                        }
                        b"blip" | b"imagedata" => {
                            if let Some(id) = attr_value(
                                e,
                                &reader,
                                &["r:embed", "embed", "r:link", "r:id", "id", "o:relid"],
                            ) {
                                if let Some(url) = ctx
                                    .rels
                                    .images
                                    .get(&id)
                                    .and_then(|path| ctx.media_urls.get(path))
                                {
                                    p.images.push(DocInlineImage {
                                        data_url: url.clone(),
                                        alt: String::new(),
                                        width_px: p.pending_img_width_px.take(),
                                    });
                                }
                            }
                        }
                        _ if p.in_r_pr => apply_run_rpr_attr(&mut p.run_style, e, &reader),
                        _ if p.in_p_pr => apply_para_ppr_attr(p, e, &reader, ctx),
                        _ => {}
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                if skip_depth == 0 && para_stack.last().is_some_and(|p| p.in_t) {
                    if let Ok(t) = e.xml_content() {
                        if let Some(p) = para_stack.last_mut() {
                            push_text_run(p, t.into_owned());
                        }
                    }
                }
            }
            Ok(Event::GeneralRef(ref e)) => {
                if skip_depth == 0 && para_stack.last().is_some_and(|p| p.in_t) {
                    let mut tmp = String::new();
                    append_ref(&mut tmp, e);
                    if let Some(p) = para_stack.last_mut() {
                        push_text_run(p, tmp);
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                if skip_depth > 0 {
                    skip_depth -= 1;
                    buf.clear();
                    continue;
                }
                match e.local_name().as_ref() {
                    b"t" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_t = false;
                        }
                    }
                    b"rPr" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_r_pr = false;
                        }
                    }
                    b"r" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_r = false;
                            p.in_r_pr = false;
                            p.in_t = false;
                        }
                    }
                    b"hyperlink" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.href = None;
                        }
                    }
                    b"pBdr" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_p_bdr = false;
                        }
                    }
                    b"tabs" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_tabs = false;
                        }
                    }
                    b"pPr" => {
                        if let Some(p) = para_stack.last_mut() {
                            p.in_p_pr = false;
                            p.in_p_bdr = false;
                            p.in_tabs = false;
                        }
                    }
                    b"p" => {
                        if let Some(mut p) = para_stack.pop() {
                            if let Some(outer) = para_stack.last_mut() {
                                if table_depth > 0 {
                                    if !p.runs.is_empty() || !p.images.is_empty() || p.border_bottom
                                    {
                                        sort_dedup_tabs(&mut p.tabs);
                                        cur_table.cur_cell.paragraphs.push(DocParagraph {
                                            align: normalize_align_for_block(p.align),
                                            indent_left_pt: p.indent_left_pt,
                                            indent_first_pt: p.indent_first_pt,
                                            space_before_pt: p.space_before_pt,
                                            space_after_pt: p.space_after_pt,
                                            border_bottom: p.border_bottom,
                                            border_bottom_double: p.border_bottom_double,
                                            tabs: p.tabs,
                                            runs: p.runs,
                                            images: p.images,
                                        });
                                    }
                                } else {
                                    let mut dummy_empty = 0u8;
                                    emit_body_paragraph(
                                        p,
                                        &mut outer.nested_blocks,
                                        &mut dummy_empty,
                                    );
                                }
                            } else if table_depth > 0 {
                                let has_content =
                                    !p.runs.is_empty() || !p.images.is_empty() || p.border_bottom;
                                let empty_run = cur_table
                                    .cur_cell
                                    .paragraphs
                                    .iter()
                                    .rev()
                                    .take_while(|prev| {
                                        prev.runs.is_empty()
                                            && prev.images.is_empty()
                                            && !prev.border_bottom
                                    })
                                    .count();
                                if has_content || empty_run < 4 {
                                    sort_dedup_tabs(&mut p.tabs);
                                    cur_table.cur_cell.paragraphs.push(DocParagraph {
                                        align: normalize_align_for_block(p.align),
                                        indent_left_pt: p.indent_left_pt,
                                        indent_first_pt: p.indent_first_pt,
                                        space_before_pt: p.space_before_pt,
                                        space_after_pt: p.space_after_pt,
                                        border_bottom: p.border_bottom,
                                        border_bottom_double: p.border_bottom_double,
                                        tabs: p.tabs,
                                        runs: p.runs,
                                        images: p.images,
                                    });
                                }
                            } else {
                                emit_body_paragraph(p, &mut blocks, &mut consecutive_empty);
                            }
                        }
                    }
                    b"tcBorders" if table_depth == 1 => cur_table.in_tc_borders = false,
                    b"tcPr" if table_depth == 1 => {
                        cur_table.in_tc_pr = false;
                        cur_table.in_tc_borders = false;
                    }
                    b"tc" if table_depth == 1 => {
                        cur_table.in_cell = false;
                        cur_table.in_tc_pr = false;
                        cur_table.in_tc_borders = false;
                        while cur_table.cur_cell.paragraphs.last().is_some_and(|p| {
                            p.runs.is_empty() && p.images.is_empty() && !p.border_bottom
                        }) {
                            cur_table.cur_cell.paragraphs.pop();
                        }
                        let cell = std::mem::take(&mut cur_table.cur_cell);
                        cur_table.cur_row.push(cell);
                    }
                    b"tr" if table_depth == 1 => {
                        let row = std::mem::take(&mut cur_table.cur_row);
                        cur_table.rows.push(row);
                    }
                    b"tblBorders" if table_depth == 1 => cur_table.in_tbl_borders = false,
                    b"tblPr" if table_depth == 1 => {
                        cur_table.in_tbl_pr = false;
                        cur_table.in_tbl_borders = false;
                    }
                    b"tbl" => {
                        if table_depth == 1 {
                            let finished = std::mem::take(&mut cur_table);
                            let (tbl_opt, rule_opt) = finalize_table(finished);
                            if let Some(tbl) = tbl_opt {
                                blocks.push(tbl);
                                if let Some(rule) = rule_opt {
                                    blocks.push(rule);
                                }
                                consecutive_empty = 0;
                            }
                        }
                        table_depth = table_depth.saturating_sub(1);
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(e.to_string()),
            _ => {}
        }
        buf.clear();
    }

    while blocks.last().is_some_and(
        |b| matches!(b, DocBlock::Paragraph { runs, border_bottom: false, .. } if runs.is_empty()),
    ) {
        blocks.pop();
    }

    Ok((blocks, truncated))
}

fn empty_rels() -> Rels {
    Rels {
        links: HashMap::new(),
        images: HashMap::new(),
        targets: HashMap::new(),
    }
}

fn parse_docx(path: &Path) -> Result<DocxDocument, String> {
    let doc_bytes = archive::read_entry_bytes(path, "word/document.xml", MAX_DOCX_XML_BYTES)?;
    let doc_rels = archive::read_entry_bytes(path, "word/_rels/document.xml.rels", 512 * 1024)
        .map(|b| parse_rels(&b, "word"))
        .unwrap_or_else(|_| empty_rels());
    let styles = archive::read_entry_bytes(path, "word/styles.xml", 1024 * 1024)
        .map(|b| parse_docx_styles(&b))
        .unwrap_or_default();
    let numbering = archive::read_entry_bytes(path, "word/numbering.xml", 512 * 1024)
        .map(|b| parse_docx_numbering(&b))
        .unwrap_or_default();
    let default_tab_stop_pt = archive::read_entry_bytes(path, "word/settings.xml", 512 * 1024)
        .ok()
        .and_then(|b| parse_docx_default_tab_stop(&b));

    let (hdr_rid, ftr_rid) = extract_header_footer_rids(&doc_bytes);
    let load_part = |rid: Option<String>| -> Option<(String, Rels)> {
        let target = doc_rels.targets.get(&rid?)?.clone();
        let bytes = archive::read_entry_bytes(path, &target, 2 * 1024 * 1024).ok()?;
        let xml = String::from_utf8(bytes).ok()?;
        let (base_dir, rels_path) = part_dir_and_rels(&target);
        let rels = archive::read_entry_bytes(path, &rels_path, 256 * 1024)
            .map(|b| parse_rels(&b, base_dir))
            .unwrap_or_else(|_| empty_rels());
        Some((xml, rels))
    };

    let header_part = load_part(hdr_rid);
    let footer_part = load_part(ftr_rid);

    let mut needed_imgs: HashMap<String, ()> = HashMap::new();
    for p in doc_rels.images.values() {
        if needed_imgs.len() < MAX_DOCX_IMAGES {
            needed_imgs.insert(p.clone(), ());
        }
    }
    if let Some((_, rels)) = &header_part {
        for p in rels.images.values() {
            if needed_imgs.len() < MAX_DOCX_IMAGES {
                needed_imgs.insert(p.clone(), ());
            }
        }
    }
    if let Some((_, rels)) = &footer_part {
        for p in rels.images.values() {
            if needed_imgs.len() < MAX_DOCX_IMAGES {
                needed_imgs.insert(p.clone(), ());
            }
        }
    }

    let media_bytes = if needed_imgs.is_empty() {
        HashMap::new()
    } else {
        archive::read_entries_matching(
            path,
            |name| needed_imgs.contains_key(name),
            MAX_MEDIA_POOL_BYTES,
        )
        .unwrap_or_default()
    };
    let media_urls: HashMap<String, String> = media_bytes
        .into_iter()
        .filter_map(|(k, v)| image_data_url(&k, &v).map(|u| (k, u)))
        .collect();

    let header = match &header_part {
        Some((xml, rels)) => parse_docx_part(
            xml,
            &DocxCtx {
                rels,
                media_urls: &media_urls,
                styles: &styles,
                numbering: &numbering,
            },
            120,
        )
        .map(|(b, _)| b)
        .unwrap_or_default(),
        None => Vec::new(),
    };

    let footer = match &footer_part {
        Some((xml, rels)) => parse_docx_part(
            xml,
            &DocxCtx {
                rels,
                media_urls: &media_urls,
                styles: &styles,
                numbering: &numbering,
            },
            120,
        )
        .map(|(b, _)| b)
        .unwrap_or_default(),
        None => Vec::new(),
    };

    let doc_xml = std::str::from_utf8(&doc_bytes).map_err(|e| e.to_string())?;
    let (blocks, truncated) = parse_docx_part(
        doc_xml,
        &DocxCtx {
            rels: &doc_rels,
            media_urls: &media_urls,
            styles: &styles,
            numbering: &numbering,
        },
        MAX_DOC_BLOCKS,
    )?;

    Ok(DocxDocument {
        header,
        blocks,
        footer,
        default_font: styles.default_font,
        default_size_pt: styles.default_size_pt,
        default_tab_stop_pt,
        truncated,
    })
}

fn col_index_from_ref(cell_ref: &str) -> Option<usize> {
    let mut col: usize = 0;
    let mut saw_letter = false;
    for b in cell_ref.bytes() {
        if b.is_ascii_alphabetic() {
            saw_letter = true;
            col = col
                .checked_mul(26)?
                .checked_add((b.to_ascii_uppercase() - b'A') as usize + 1)?;
        } else {
            break;
        }
    }
    if saw_letter {
        Some(col - 1)
    } else {
        None
    }
}

fn parse_shared_strings(xml_bytes: &[u8]) -> Vec<String> {
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return Vec::new();
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    let mut in_si = false;
    let mut in_t = false;
    let mut current = String::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"si" => {
                    in_si = true;
                    current.clear();
                }
                b"t" if in_si => in_t = true,
                _ => {}
            },
            Ok(Event::Empty(ref e)) if e.local_name().as_ref() == b"si" => {
                out.push(String::new());
            }
            Ok(Event::Text(ref e)) if in_t => {
                if let Ok(t) = e.xml_content() {
                    current.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(ref e)) if in_t => append_ref(&mut current, e),
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"si" => {
                    in_si = false;
                    in_t = false;
                    out.push(std::mem::take(&mut current));
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn parse_workbook_sheets(wb_bytes: &[u8], rels: &Rels) -> Vec<(String, String)> {
    let Ok(xml) = std::str::from_utf8(wb_bytes) else {
        return Vec::new();
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut out = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e))
                if e.local_name().as_ref() == b"sheet" =>
            {
                let name = attr_local_value(e, &reader, b"name").unwrap_or_default();
                let rid = attr_value(e, &reader, &["r:id", "id"]).unwrap_or_default();
                if let Some(target) = rels.targets.get(&rid) {
                    out.push((
                        if name.is_empty() {
                            format!("Sheet {}", out.len() + 1)
                        } else {
                            name
                        },
                        target.clone(),
                    ));
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    out
}

fn parse_worksheet(xml_bytes: &[u8], shared: &[String]) -> (Vec<Vec<String>>, bool) {
    let Ok(xml) = std::str::from_utf8(xml_bytes) else {
        return (Vec::new(), false);
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut truncated = false;

    let mut cur_row: Vec<String> = Vec::new();
    let mut in_cell = false;
    let mut cell_type = String::new();
    let mut cell_col: usize = 0;
    let mut in_v = false;
    let mut in_t = false;
    let mut cell_val = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"row" => {
                    if rows.len() >= MAX_XLSX_ROWS {
                        truncated = true;
                        break;
                    }
                    cur_row.clear();
                }
                b"c" => {
                    in_cell = true;
                    cell_type = attr_local_value(e, &reader, b"t").unwrap_or_default();
                    cell_col = attr_local_value(e, &reader, b"r")
                        .and_then(|r| col_index_from_ref(&r))
                        .unwrap_or(cur_row.len());
                    cell_val.clear();
                }
                b"v" if in_cell => in_v = true,
                b"t" if in_cell => in_t = true,
                _ => {}
            },
            Ok(Event::Text(ref e)) if in_v || in_t => {
                if let Ok(t) = e.xml_content() {
                    cell_val.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(ref e)) if in_v || in_t => append_ref(&mut cell_val, e),
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"v" => in_v = false,
                b"t" => in_t = false,
                b"c" if in_cell => {
                    in_cell = false;
                    in_v = false;
                    in_t = false;
                    let resolved = match cell_type.as_str() {
                        "s" => cell_val
                            .trim()
                            .parse::<usize>()
                            .ok()
                            .and_then(|i| shared.get(i).cloned())
                            .unwrap_or_default(),
                        "b" => match cell_val.trim() {
                            "1" | "true" | "TRUE" => "TRUE".into(),
                            _ => "FALSE".into(),
                        },
                        _ => std::mem::take(&mut cell_val),
                    };
                    if cell_col < MAX_XLSX_COLS {
                        if cur_row.len() <= cell_col {
                            cur_row.resize(cell_col + 1, String::new());
                        }
                        cur_row[cell_col] = resolved;
                    } else {
                        truncated = true;
                    }
                }
                b"row" => {
                    while cur_row.last().is_some_and(|c| c.is_empty()) {
                        cur_row.pop();
                    }
                    rows.push(std::mem::take(&mut cur_row));
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    while rows.last().is_some_and(|r| r.is_empty()) {
        rows.pop();
    }
    (rows, truncated)
}

fn numeric_suffix(name: &str) -> usize {
    let stem = name.rsplit('/').next().unwrap_or(name);
    let stem = stem.split('.').next().unwrap_or(stem);
    let digits: String = stem.chars().filter(|c| c.is_ascii_digit()).collect();
    digits.parse().unwrap_or(usize::MAX)
}

fn parse_xlsx(path: &Path) -> Result<Vec<SheetData>, String> {
    let files = archive::read_entries_matching(
        path,
        |name| {
            name == "xl/workbook.xml"
                || name == "xl/_rels/workbook.xml.rels"
                || name == "xl/sharedStrings.xml"
                || (name.starts_with("xl/worksheets/sheet") && name.ends_with(".xml"))
        },
        MAX_OFFICE_POOL_BYTES,
    )?;

    let shared = files
        .get("xl/sharedStrings.xml")
        .map(|b| parse_shared_strings(b))
        .unwrap_or_default();

    let rels = files
        .get("xl/_rels/workbook.xml.rels")
        .map(|b| parse_rels(b, "xl"))
        .unwrap_or_else(|| Rels {
            links: HashMap::new(),
            images: HashMap::new(),
            targets: HashMap::new(),
        });

    let mut ordered = files
        .get("xl/workbook.xml")
        .map(|b| parse_workbook_sheets(b, &rels))
        .unwrap_or_default();

    if ordered.is_empty() {
        let mut sheet_keys: Vec<String> = files
            .keys()
            .filter(|k| k.starts_with("xl/worksheets/") && k.ends_with(".xml"))
            .cloned()
            .collect();
        sheet_keys.sort_by_key(|k| numeric_suffix(k));
        for (i, k) in sheet_keys.into_iter().enumerate() {
            ordered.push((format!("Sheet {}", i + 1), k));
        }
    }

    if ordered.is_empty() {
        return Err("missing worksheets".into());
    }

    let mut sheets = Vec::new();
    for (name, target) in ordered.into_iter().take(MAX_XLSX_SHEETS) {
        if let Some(bytes) = files.get(&target) {
            let (rows, truncated) = parse_worksheet(bytes, &shared);
            sheets.push(SheetData {
                name,
                rows,
                truncated,
            });
        }
    }
    Ok(sheets)
}

fn parse_pptx_slide(
    slide_bytes: &[u8],
    rels: &Rels,
    media_urls: &HashMap<String, String>,
) -> (Vec<String>, Vec<String>) {
    let Ok(xml) = std::str::from_utf8(slide_bytes) else {
        return (Vec::new(), Vec::new());
    };
    let mut reader = Reader::from_str(xml);
    let mut buf = Vec::new();
    let mut paragraphs = Vec::new();
    let mut images = Vec::new();
    let mut in_p = false;
    let mut in_t = false;
    let mut cur_p = String::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => match e.local_name().as_ref() {
                b"p" => {
                    in_p = true;
                    cur_p.clear();
                }
                b"t" if in_p => in_t = true,
                b"br" if in_p => cur_p.push('\n'),
                b"blip" => {
                    if let Some(id) = attr_value(e, &reader, &["r:embed", "embed"]) {
                        if let Some(url) = rels.images.get(&id).and_then(|p| media_urls.get(p)) {
                            images.push(url.clone());
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Empty(ref e)) => match e.local_name().as_ref() {
                b"br" if in_p => cur_p.push('\n'),
                b"blip" => {
                    if let Some(id) = attr_value(e, &reader, &["r:embed", "embed"]) {
                        if let Some(url) = rels.images.get(&id).and_then(|p| media_urls.get(p)) {
                            images.push(url.clone());
                        }
                    }
                }
                _ => {}
            },
            Ok(Event::Text(ref e)) if in_t => {
                if let Ok(t) = e.xml_content() {
                    cur_p.push_str(&t);
                }
            }
            Ok(Event::GeneralRef(ref e)) if in_t => append_ref(&mut cur_p, e),
            Ok(Event::End(ref e)) => match e.local_name().as_ref() {
                b"t" => in_t = false,
                b"p" if in_p => {
                    in_p = false;
                    in_t = false;
                    let trimmed = cur_p.trim();
                    if !trimmed.is_empty() {
                        paragraphs.push(trimmed.to_string());
                    }
                }
                _ => {}
            },
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }
    (paragraphs, images)
}

fn parse_pptx(path: &Path) -> Result<Vec<SlideData>, String> {
    let entries = archive::list_entries(path)?;
    let mut slide_paths: Vec<String> = entries
        .iter()
        .filter(|e| !e.is_dir)
        .map(|e| e.name.as_str())
        .filter(|n| n.starts_with("ppt/slides/slide") && n.ends_with(".xml"))
        .map(str::to_string)
        .collect();
    if slide_paths.is_empty() {
        return Err("missing slides".into());
    }
    slide_paths.sort_by_key(|p| numeric_suffix(p));
    slide_paths.truncate(MAX_PPTX_SLIDES);

    let files = archive::read_entries_matching(
        path,
        |name| {
            slide_paths.iter().any(|s| s == name)
                || (name.starts_with("ppt/slides/_rels/") && name.ends_with(".rels"))
                || name.starts_with("ppt/media/")
        },
        MAX_OFFICE_POOL_BYTES,
    )?;

    let media_urls: HashMap<String, String> = files
        .iter()
        .filter(|(k, _)| k.starts_with("ppt/media/"))
        .filter_map(|(k, v)| image_data_url(k, v).map(|u| (k.clone(), u)))
        .collect();

    let mut slides = Vec::new();
    for (idx, slide_path) in slide_paths.into_iter().enumerate() {
        let Some(slide_bytes) = files.get(&slide_path) else {
            continue;
        };
        let filename = slide_path.rsplit('/').next().unwrap_or("");
        let rels_path = format!("ppt/slides/_rels/{filename}.rels");
        let rels = files
            .get(&rels_path)
            .map(|b| parse_rels(b, "ppt/slides"))
            .unwrap_or_else(|| Rels {
                links: HashMap::new(),
                images: HashMap::new(),
                targets: HashMap::new(),
            });
        let (paragraphs, images) = parse_pptx_slide(slide_bytes, &rels, &media_urls);
        slides.push(SlideData {
            number: idx + 1,
            paragraphs,
            images,
        });
    }
    Ok(slides)
}

fn detect_csv_delimiter(raw: &str) -> char {
    let lines: Vec<&str> = raw
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(5)
        .collect();
    if lines.is_empty() {
        return ',';
    }
    let mut best = ',';
    let mut best_score = 0usize;
    for sep in [',', ';', '\t'] {
        let counts: Vec<usize> = lines.iter().map(|l| l.matches(sep).count()).collect();
        let min_c = counts.iter().copied().min().unwrap_or(0);
        if min_c > 0 && min_c > best_score {
            best_score = min_c;
            best = sep;
        }
    }
    best
}

pub fn parse_csv(raw: &str, delimiter: char, max_rows: usize) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if !row.iter().all(|s| s.is_empty()) || rows.is_empty() {
                rows.push(std::mem::take(&mut row));
                if rows.len() >= max_rows {
                    return rows;
                }
            } else {
                row.clear();
            }
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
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
                "window.__whatrustPreviewLoad&&window.__whatrustPreviewLoad({id});"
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
                .initialization_script(crate::look::init_script(&handle));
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
    let session = {
        let state = app.state::<PreviewState>();
        let inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        inner
            .current
            .clone()
            .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?
    };
    tauri::async_runtime::spawn_blocking(move || build_payload(&session))
        .await
        .map_err(|e| e.to_string())?
}

/// Prompt Save As for the previewed file, persist it, and record it in `Downloads`.
#[tauri::command]
pub async fn save_preview_as(
    window: Webview,
    app: AppHandle,
) -> Result<Option<SaveResult>, String> {
    ensure_preview_window(&window, &app)?;
    let (session_id, src_path, suggested, is_temp) = {
        let state = app.state::<PreviewState>();
        let inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = inner
            .current
            .as_ref()
            .ok_or_else(|| tr("Nenhum arquivo para salvar.").into_owned())?;
        (s.id, s.path.clone(), s.name.clone(), s.is_temp)
    };

    let app_clone = app.clone();
    let parent_win = window.window();
    let dest = tauri::async_runtime::spawn_blocking(move || {
        let dest = crate::window::save_as_dialog(&app_clone, &parent_win, &suggested)?;
        if dest != src_path {
            std::fs::copy(&src_path, &dest).ok()?;
            if is_temp && crate::downloads::is_staged(&src_path) {
                crate::downloads::discard_staged(&src_path);
            }
        }
        Some(dest)
    })
    .await
    .map_err(|e| e.to_string())?;

    let Some(dest) = dest else {
        return Ok(None);
    };
    let new_name = dest
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".into());
    app.state::<crate::downloads::Downloads>()
        .record_finished(dest.clone());
    {
        let state = app.state::<PreviewState>();
        let mut inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(s) = inner.current.as_mut().filter(|s| s.id == session_id) {
            s.path = dest;
            s.name = new_name.clone();
            s.is_temp = false;
        }
    }
    let _ = window.window().set_title(&format!("Zeph — {new_name}"));
    Ok(Some(SaveResult { name: new_name }))
}

/// Extract a previewed ZIP archive flat into a folder chosen by the user.
#[tauri::command]
pub async fn extract_preview_zip(
    window: Webview,
    app: AppHandle,
) -> Result<Option<ExtractResultView>, String> {
    ensure_preview_window(&window, &app)?;
    let (session_id, zip_path) = {
        let state = app.state::<PreviewState>();
        let inner = state.0.lock().unwrap_or_else(|e| e.into_inner());
        let s = inner
            .current
            .as_ref()
            .ok_or_else(|| tr("Arquivo não encontrado ou já removido.").into_owned())?;
        (s.id, s.path.clone())
    };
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
    use crate::archive::tests::build_test_zip;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zeph-pv-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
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
    fn extension_classification_covers_core_formats() {
        assert_eq!(classify_extension("DOCX"), FileKind::Docx);
        assert_eq!(classify_extension("xlsx"), FileKind::Xlsx);
        assert_eq!(classify_extension("pptx"), FileKind::Pptx);
        assert_eq!(classify_extension("md"), FileKind::Markdown);
        assert_eq!(classify_extension("svg"), FileKind::Image("image/svg+xml"));
        assert_eq!(classify_extension("exe"), FileKind::Unsupported);
    }

    #[test]
    fn parses_synthetic_docx_with_heading_styles_links_table_and_media() {
        let d = scratch("docx");
        let p = d.join("sample.docx");
        let rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="https://example.com" TargetMode="External"/>
  <Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/logo.png"/>
  <Relationship Id="rIdBad" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink" Target="javascript:alert(1)" TargetMode="External"/>
</Relationships>"#;
        let doc = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:body>
    <w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Agenda &amp; Notes</w:t></w:r></w:p>
    <w:p><w:r><w:rPr><w:b/></w:rPr><w:t>Bold</w:t></w:r><w:hyperlink r:id="rId1"><w:r><w:t> link</w:t></w:r></w:hyperlink><w:hyperlink r:id="rIdBad"><w:r><w:t> safe</w:t></w:r></w:hyperlink></w:p>
    <w:p><w:r><a:blip r:embed="rId2"/></w:r></w:p>
    <w:tbl><w:tr><w:tc><w:p><w:r><w:t>Cell 1</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Cell 2</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
  </w:body>
</w:document>"#;
        let zip = build_test_zip(&[
            ("word/_rels/document.xml.rels", rels.as_slice(), true),
            ("word/document.xml", doc.as_slice(), true),
            (
                "word/media/logo.png",
                b"\x89PNG\r\n\x1a\n123".as_slice(),
                false,
            ),
        ]);
        std::fs::write(&p, zip).unwrap();
        let doc = parse_docx(&p).unwrap();
        assert!(!doc.truncated);
        assert!(
            matches!(&doc.blocks[0], DocBlock::Heading { level: 1, runs, .. } if runs[0].text == "Agenda & Notes")
        );
        assert!(
            matches!(&doc.blocks[1], DocBlock::Paragraph { runs, .. } if runs[0].bold && runs[1].href.as_deref() == Some("https://example.com") && runs[2].href.is_none())
        );
        assert!(
            matches!(&doc.blocks[2], DocBlock::Image { data_url, .. } if data_url.starts_with("data:image/png;base64,"))
        );
        assert!(matches!(
            &doc.blocks[3],
            DocBlock::Table { bordered: false, rows } if rows[0][1].paragraphs[0].runs[0].text == "Cell 2"
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parses_formal_letter_docx_with_header_borderless_table_merges_and_filters_hidden_xml() {
        let d = scratch("docx-formal");
        let p = d.join("surat.docx");
        let rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rHdr1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/header" Target="header1.xml"/>
</Relationships>"#;
        let hdr_rels = br#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
  <Relationship Id="rLogo" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/image" Target="media/kop.png"/>
</Relationships>"#;
        let styles = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:docDefaults><w:rPrDefault><w:rPr><w:rFonts w:ascii="Times New Roman"/><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>
  <w:style w:type="paragraph" w:styleId="KopJudul">
    <w:pPr><w:jc w:val="center"/></w:pPr>
    <w:rPr><w:b/><w:color w:val="1B4F72"/><w:sz w:val="28"/></w:rPr>
  </w:style>
</w:styles>"#;
        let settings = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:settings xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main">
  <w:defaultTabStop w:val="720"/>
</w:settings>"#;
        let header = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:hdr xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main">
  <w:tbl>
    <w:tblPr><w:tblStyle w:val="TableGrid"/><w:tblBorders><w:top w:val="none"/><w:bottom w:val="single" w:sz="24"/><w:left w:val="none"/><w:right w:val="none"/><w:insideH w:val="none"/><w:insideV w:val="none"/></w:tblBorders></w:tblPr>
    <w:tr>
      <w:tc><w:tcPr><w:vMerge w:val="restart"/></w:tcPr><w:p><w:r><a:blip r:embed="rLogo"/></w:r></w:p></w:tc>
      <w:tc><w:tcPr><w:gridSpan w:val="2"/></w:tcPr><w:p><w:pPr><w:pStyle w:val="KopJudul"/><w:pBdr><w:bottom w:val="double"/></w:pBdr></w:pPr><w:r><w:t>PANITIA KEGIATAN</w:t></w:r></w:p></w:tc>
    </w:tr>
    <w:tr>
      <w:tc><w:tcPr><w:vMerge/></w:tcPr><w:p/></w:tc>
      <w:tc><w:p><w:r><w:t>Sub 1</w:t></w:r></w:p></w:tc>
      <w:tc><w:p><w:r><w:t>Sub 2</w:t></w:r></w:p></w:tc>
    </w:tr>
  </w:tbl>
</w:hdr>"#;
        let doc = br#"<?xml version="1.0" encoding="UTF-8"?>
<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape">
  <w:body>
    <w:p>
      <w:pPr><w:tabs><w:tab w:val="clear" w:pos="720"/><w:tab w:val="left" w:pos="2160"/><w:tab w:val="right" w:pos="8640"/></w:tabs></w:pPr>
      <w:r><w:t>Yth. </w:t></w:r>
      <w:r><w:instrText>PAGE \* MERGEFORMAT</w:instrText></w:r>
      <w:del><w:r><w:delText>SALAH</w:delText></w:r></w:del>
      <mc:AlternateContent>
        <mc:Choice Requires="wps"><w:drawing><wps:txbx><w:txbxContent><w:p><w:r><w:t>Kotak</w:t></w:r></w:p></w:txbxContent></wps:txbx></w:drawing></mc:Choice>
        <mc:Fallback><w:p><w:r><w:t>DUPLIKAT</w:t></w:r></w:p></mc:Fallback>
      </mc:AlternateContent>
      <w:r><w:t>Pimpinan</w:t></w:r>
    </w:p>
    <w:sectPr><w:headerReference w:type="default" r:id="rHdr1"/></w:sectPr>
  </w:body>
</w:document>"#;
        let zip = build_test_zip(&[
            ("word/_rels/document.xml.rels", rels.as_slice(), true),
            ("word/_rels/header1.xml.rels", hdr_rels.as_slice(), true),
            ("word/styles.xml", styles.as_slice(), true),
            ("word/settings.xml", settings.as_slice(), true),
            ("word/header1.xml", header.as_slice(), true),
            ("word/document.xml", doc.as_slice(), true),
            (
                "word/media/kop.png",
                b"\x89PNG\r\n\x1a\n123".as_slice(),
                false,
            ),
        ]);
        std::fs::write(&p, zip).unwrap();
        let res = parse_docx(&p).unwrap();
        assert_eq!(res.default_font.as_deref(), Some("serif"));
        assert_eq!(res.default_size_pt, Some(12.0));
        assert_eq!(res.default_tab_stop_pt, Some(36.0));
        assert_eq!(res.header.len(), 2);
        match &res.header[0] {
            DocBlock::Table { bordered, rows } => {
                assert!(!bordered);
                assert_eq!(rows.len(), 2);
                assert_eq!(rows[0].len(), 2);
                assert_eq!(rows[0][0].row_span, 2);
                assert_eq!(rows[0][0].paragraphs[0].images.len(), 1);
                assert_eq!(rows[0][1].col_span, 2);
                assert!(rows[0][1].paragraphs[0].border_bottom_double);
                assert_eq!(
                    rows[0][1].paragraphs[0].runs[0].color.as_deref(),
                    Some("#1B4F72")
                );
                assert_eq!(rows[1].len(), 2);
            }
            other => panic!("expected header table, got {other:?}"),
        }
        assert!(matches!(&res.header[1], DocBlock::Rule { double: true }));
        match &res.blocks[0] {
            DocBlock::Paragraph { tabs, runs, .. } => {
                let text: String = runs.iter().map(|r| r.text.as_str()).collect();
                assert_eq!(text, "Yth. Pimpinan");
                assert_eq!(tabs.len(), 2);
                assert_eq!(tabs[0].align, "left");
                assert_eq!(tabs[0].pos_pt, 108.0);
                assert_eq!(tabs[1].align, "right");
                assert_eq!(tabs[1].pos_pt, 432.0);
                assert!(!text.contains("MERGEFORMAT"));
                assert!(!text.contains("SALAH"));
                assert!(!text.contains("DUPLIKAT"));
            }
            other => panic!("expected outer paragraph, got {other:?}"),
        }
        assert!(matches!(
            &res.blocks[1],
            DocBlock::Paragraph { runs, .. } if runs.iter().map(|r| r.text.as_str()).collect::<String>() == "Kotak"
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parses_synthetic_xlsx_shared_strings_and_sparse_columns() {
        let d = scratch("xlsx");
        let p = d.join("sheet.xlsx");
        let wb = br#"<?xml version="1.0"?><workbook xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="Anggaran" r:id="rId1"/></sheets></workbook>"#;
        let rels = br#"<?xml version="1.0"?><Relationships><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let ss =
            br#"<?xml version="1.0"?><sst><si><t>Item</t></si><si><r><t>Total</t></r></si></sst>"#;
        let s1 = br#"<?xml version="1.0"?><worksheet><sheetData><row r="1"><c r="A1" t="s"><v>0</v></c><c r="C1" t="s"><v>1</v></c></row><row r="2"><c r="A2" t="inlineStr"><is><t>Tinta</t></is></c><c r="C2"><v>42</v></c></row></sheetData></worksheet>"#;
        let zip = build_test_zip(&[
            ("xl/workbook.xml", wb.as_slice(), true),
            ("xl/_rels/workbook.xml.rels", rels.as_slice(), true),
            ("xl/sharedStrings.xml", ss.as_slice(), true),
            ("xl/worksheets/sheet1.xml", s1.as_slice(), true),
        ]);
        std::fs::write(&p, zip).unwrap();
        let sheets = parse_xlsx(&p).unwrap();
        assert_eq!(sheets.len(), 1);
        assert_eq!(sheets[0].name, "Anggaran");
        assert_eq!(sheets[0].rows[0], vec!["Item", "", "Total"]);
        assert_eq!(sheets[0].rows[1], vec!["Tinta", "", "42"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn parses_pptx_slides_in_numeric_order() {
        let d = scratch("pptx");
        let p = d.join("deck.pptx");
        let s2 = br#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:p><a:r><a:t>Two</a:t></a:r></a:p></p:sld>"#;
        let s10 = br#"<p:sld xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main"><a:p><a:r><a:t>Ten</a:t></a:r></a:p></p:sld>"#;
        let zip = build_test_zip(&[
            ("ppt/slides/slide10.xml", s10, true),
            ("ppt/slides/slide2.xml", s2, true),
        ]);
        std::fs::write(&p, zip).unwrap();
        let slides = parse_pptx(&p).unwrap();
        assert_eq!(slides.len(), 2);
        assert_eq!(slides[0].paragraphs, vec!["Two"]);
        assert_eq!(slides[1].paragraphs, vec!["Ten"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn csv_parser_handles_quotes_and_commas() {
        let rows = parse_csv("name,note\n\"Ali, B\",\"said \"\"hi\"\"\"\n", ',', 100);
        assert_eq!(
            rows,
            vec![vec!["name", "note"], vec!["Ali, B", "said \"hi\""]]
        );
    }
}
