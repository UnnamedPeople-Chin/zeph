//! Pure-Rust safe ZIP reader and flat extractor for WhatsApp batch downloads
//! and document/archive previews. Uses `flate2` already present in `Cargo.lock`
//! so no new crates are pulled into the offline build graph.

use crate::i18n::{tr, trf};
use flate2::read::DeflateDecoder;
use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const MAX_ENTRIES: usize = 500;
pub const MAX_ENTRY_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_RATIO: u64 = 100;

const EOCD_SIG: [u8; 4] = *b"PK\x05\x06";
const CD_SIG: [u8; 4] = *b"PK\x01\x02";
const LFH_SIG: [u8; 4] = *b"PK\x03\x04";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ZipEntryInfo {
    pub name: String,
    pub uncompressed_size: u64,
    pub compressed_size: u64,
    pub is_dir: bool,
    pub method: u16,
    pub encrypted: bool,
}

#[derive(Debug, Clone)]
struct CentralEntry {
    info: ZipEntryInfo,
    local_header_offset: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtractResult {
    pub extracted: Vec<PathBuf>,
    pub skipped: usize,
}

fn u16_le(b: &[u8]) -> u16 {
    u16::from_le_bytes([b[0], b[1]])
}

fn u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

fn u64_le(b: &[u8]) -> u64 {
    u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]])
}

fn find_eocd(file: &mut File, len: u64) -> Result<(u64, u32, u32), String> {
    if len < 22 {
        return Err(tr("Arquivo ZIP inválido ou truncado.").into_owned());
    }
    let tail_len = len.min(22 + 65_535) as usize;
    let tail_start = len - tail_len as u64;
    file.seek(SeekFrom::Start(tail_start))
        .map_err(|e| e.to_string())?;
    let mut tail = vec![0u8; tail_len];
    file.read_exact(&mut tail).map_err(|e| e.to_string())?;

    let mut pos = tail_len - 22;
    loop {
        if tail[pos..pos + 4] == EOCD_SIG {
            let comment_len = u16_le(&tail[pos + 20..pos + 22]) as usize;
            if pos + 22 + comment_len == tail_len {
                let disk = u16_le(&tail[pos + 4..pos + 6]);
                let cd_disk = u16_le(&tail[pos + 6..pos + 8]);
                if disk != 0 || cd_disk != 0 {
                    return Err(tr("Arquivos ZIP divididos não são suportados.").into_owned());
                }
                let cd_size = u32_le(&tail[pos + 12..pos + 16]);
                let cd_offset = u32_le(&tail[pos + 16..pos + 20]);
                let eocd_offset = tail_start + pos as u64;
                return Ok((eocd_offset, cd_offset, cd_size));
            }
        }
        if pos == 0 {
            break;
        }
        pos -= 1;
    }
    Err(tr("Arquivo ZIP inválido ou truncado.").into_owned())
}

fn parse_zip64_extra(
    extra: &[u8],
    uncompressed: &mut u64,
    compressed: &mut u64,
    local_offset: &mut u64,
    need_uncomp: bool,
    need_comp: bool,
    need_offset: bool,
) {
    let mut i = 0;
    while i + 4 <= extra.len() {
        let tag = u16_le(&extra[i..i + 2]);
        let sz = u16_le(&extra[i + 2..i + 4]) as usize;
        i += 4;
        if i + sz > extra.len() {
            break;
        }
        if tag == 0x0001 {
            let field = &extra[i..i + sz];
            let mut cursor = 0;
            if need_uncomp && cursor + 8 <= field.len() {
                *uncompressed = u64_le(&field[cursor..cursor + 8]);
                cursor += 8;
            }
            if need_comp && cursor + 8 <= field.len() {
                *compressed = u64_le(&field[cursor..cursor + 8]);
                cursor += 8;
            }
            if need_offset && cursor + 8 <= field.len() {
                *local_offset = u64_le(&field[cursor..cursor + 8]);
            }
            return;
        }
        i += sz;
    }
}

fn read_central_directory(file: &mut File) -> Result<Vec<CentralEntry>, String> {
    let len = file.metadata().map_err(|e| e.to_string())?.len();
    let (eocd_offset, cd_offset, cd_size) = find_eocd(file, len)?;
    let cd_offset = u64::from(cd_offset);
    let cd_size = u64::from(cd_size);

    // Reject impossible central directory sizes (also blocks Zip64 archives > 4 GB
    // without a ZIP64 EOCD locator cleanly).
    if cd_offset == u64::from(u32::MAX)
        || cd_size == u64::from(u32::MAX)
        || cd_size > 16 * 1024 * 1024
        || cd_offset.saturating_add(cd_size) > eocd_offset
    {
        return Err(tr("Arquivo ZIP inválido ou muito grande.").into_owned());
    }

    file.seek(SeekFrom::Start(cd_offset))
        .map_err(|e| e.to_string())?;
    let mut cd = vec![0u8; cd_size as usize];
    file.read_exact(&mut cd).map_err(|e| e.to_string())?;

    let mut entries = Vec::new();
    let mut pos = 0usize;
    while pos < cd.len() {
        if pos + 46 > cd.len() || cd[pos..pos + 4] != CD_SIG {
            return Err(tr("Arquivo ZIP inválido ou truncado.").into_owned());
        }
        let flags = u16_le(&cd[pos + 8..pos + 10]);
        let method = u16_le(&cd[pos + 10..pos + 12]);
        let comp32 = u32_le(&cd[pos + 20..pos + 24]);
        let uncomp32 = u32_le(&cd[pos + 24..pos + 28]);
        let name_len = u16_le(&cd[pos + 28..pos + 30]) as usize;
        let extra_len = u16_le(&cd[pos + 30..pos + 32]) as usize;
        let comment_len = u16_le(&cd[pos + 32..pos + 34]) as usize;
        let offset32 = u32_le(&cd[pos + 42..pos + 46]);

        let header_end = pos + 46;
        let name_end = header_end + name_len;
        let extra_end = name_end + extra_len;
        let next = extra_end + comment_len;
        if next > cd.len() {
            return Err(tr("Arquivo ZIP inválido ou truncado.").into_owned());
        }

        let name = String::from_utf8_lossy(&cd[header_end..name_end]).into_owned();
        let mut compressed_size = u64::from(comp32);
        let mut uncompressed_size = u64::from(uncomp32);
        let mut local_header_offset = u64::from(offset32);

        if comp32 == u32::MAX || uncomp32 == u32::MAX || offset32 == u32::MAX {
            parse_zip64_extra(
                &cd[name_end..extra_end],
                &mut uncompressed_size,
                &mut compressed_size,
                &mut local_header_offset,
                uncomp32 == u32::MAX,
                comp32 == u32::MAX,
                offset32 == u32::MAX,
            );
        }

        let is_dir = name.ends_with('/') || name.ends_with('\\');
        let encrypted = (flags & 0x0001) != 0;
        entries.push(CentralEntry {
            info: ZipEntryInfo {
                name,
                uncompressed_size,
                compressed_size,
                is_dir,
                method,
                encrypted,
            },
            local_header_offset,
        });
        if entries.len() > MAX_ENTRIES {
            return Err(trf("O arquivo ZIP tem mais de {0} itens.", &[&MAX_ENTRIES]));
        }
        pos = next;
    }
    Ok(entries)
}

fn check_ratio(uncompressed: u64, compressed: u64) -> Result<(), String> {
    if uncompressed > 1_048_576 && (compressed == 0 || uncompressed / compressed > MAX_RATIO) {
        return Err(tr("Taxa de compressão do arquivo ZIP suspeita.").into_owned());
    }
    Ok(())
}

fn stream_entry<W: Write>(
    file: &mut File,
    entry: &CentralEntry,
    max_bytes: u64,
    writer: &mut W,
) -> Result<u64, String> {
    if entry.info.encrypted {
        return Err(tr("Arquivos ZIP protegidos por senha não são suportados.").into_owned());
    }
    if entry.info.uncompressed_size > max_bytes {
        return Err(
            tr("Um dos arquivos no ZIP excede o limite de tamanho permitido.").into_owned(),
        );
    }
    check_ratio(entry.info.uncompressed_size, entry.info.compressed_size)?;
    if entry.local_header_offset.checked_add(30).is_none() {
        return Err(tr("Arquivo ZIP inválido ou truncado.").into_owned());
    }
    file.seek(SeekFrom::Start(entry.local_header_offset))
        .map_err(|e| e.to_string())?;
    let mut lfh = [0u8; 30];
    file.read_exact(&mut lfh).map_err(|e| e.to_string())?;
    if lfh[..4] != LFH_SIG {
        return Err(tr("Arquivo ZIP inválido ou truncado.").into_owned());
    }
    let name_len = u16_le(&lfh[26..28]) as i64;
    let extra_len = u16_le(&lfh[28..30]) as i64;
    file.seek(SeekFrom::Current(name_len + extra_len))
        .map_err(|e| e.to_string())?;

    let comp_reader = (&mut *file).take(entry.info.compressed_size);
    let mut buf = [0u8; 32 * 1024];
    let mut written: u64 = 0;

    match entry.info.method {
        0 => {
            if entry.info.compressed_size > max_bytes {
                return Err(
                    tr("Um dos arquivos no ZIP excede o limite de tamanho permitido.").into_owned(),
                );
            }
            let mut limited = comp_reader.take(max_bytes + 1);
            loop {
                let n = limited.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                written += n as u64;
                if written > max_bytes {
                    return Err(
                        tr("Um dos arquivos no ZIP excede o limite de tamanho permitido.")
                            .into_owned(),
                    );
                }
                writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
        }
        8 => {
            let decoder = DeflateDecoder::new(comp_reader);
            let mut limited = decoder.take(max_bytes + 1);
            loop {
                let n = limited.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                written += n as u64;
                if written > max_bytes {
                    return Err(
                        tr("Um dos arquivos no ZIP excede o limite de tamanho permitido.")
                            .into_owned(),
                    );
                }
                check_ratio(written, entry.info.compressed_size)?;
                writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
        }
        other => {
            return Err(trf(
                "Método de compressão ZIP não suportado ({0}).",
                &[&other],
            ));
        }
    }
    writer.flush().map_err(|e| e.to_string())?;
    Ok(written)
}

/// List central-directory entries in a ZIP file.
pub fn list_entries(path: &Path) -> Result<Vec<ZipEntryInfo>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let entries = read_central_directory(&mut file)?;
    Ok(entries.into_iter().map(|e| e.info).collect())
}

/// Read a single ZIP entry into memory up to `max_bytes`.
pub fn read_entry_bytes(
    path: &Path,
    target_name: &str,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let entries = read_central_directory(&mut file)?;
    let entry = entries
        .into_iter()
        .find(|e| e.info.name == target_name)
        .ok_or_else(|| format!("missing entry: {target_name}"))?;
    let cap = (entry.info.uncompressed_size as usize).min(max_bytes);
    let mut out = Vec::with_capacity(cap);
    stream_entry(&mut file, &entry, max_bytes as u64, &mut out)?;
    Ok(out)
}

/// Read every ZIP entry matching `predicate`, enforcing a cumulative decoded byte budget.
pub fn read_entries_matching(
    path: &Path,
    predicate: impl Fn(&str) -> bool,
    max_total_bytes: usize,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let entries = read_central_directory(&mut file)?;
    let mut out = HashMap::new();
    let mut remaining = max_total_bytes;
    for entry in entries {
        if entry.info.is_dir || !predicate(&entry.info.name) {
            continue;
        }
        if remaining == 0 {
            break;
        }
        let mut buf = Vec::new();
        let Ok(read) = stream_entry(&mut file, &entry, remaining as u64, &mut buf) else {
            continue;
        };
        remaining = remaining.saturating_sub(read as usize);
        out.insert(entry.info.name, buf);
    }
    Ok(out)
}

fn is_windows_reserved_stem(stem: &str) -> bool {
    let upper = stem.to_ascii_uppercase();
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL") {
        return true;
    }
    if upper.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(upper.as_bytes()[3], b'1'..=b'9')
    {
        return true;
    }
    false
}

/// Convert any ZIP member name into a safe flat file name in a destination folder
/// (prevents Zip-Slip traversal, strips metadata junk, guards Windows reserved names).
pub fn sanitize_flat_name(entry_name: &str) -> Option<String> {
    if entry_name.ends_with('/') || entry_name.ends_with('\\') {
        return None;
    }
    let normalized = entry_name.replace('\\', "/");
    let mut segments = normalized.split('/').filter(|s| !s.is_empty());
    let first = segments.next()?;
    if first.eq_ignore_ascii_case("__MACOSX") {
        return None;
    }
    let base = normalized.rsplit('/').next()?.trim();
    if base.is_empty() || base == "." || base == ".." || base.eq_ignore_ascii_case(".DS_Store") {
        return None;
    }
    let cleaned: String = base
        .chars()
        .filter(|&c| {
            !c.is_control() && !matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
        })
        .collect();
    let trimmed = cleaned.trim().trim_end_matches(['.', ' ']);
    if trimmed.is_empty() || trimmed == "." || trimmed == ".." {
        return None;
    }
    let cleaned_alias = crate::downloads::drop_alias_extension(trimmed).to_string();
    let stem = cleaned_alias.split('.').next().unwrap_or(&cleaned_alias);
    if is_windows_reserved_stem(stem) {
        Some(format!("_{cleaned_alias}"))
    } else {
        Some(cleaned_alias)
    }
}

/// Pick a non-colliding path inside `dir` (preserving `.ext`, appending ` (1)`, ` (2)`...).
pub fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let candidate = dir.join(filename);
    if !candidate.exists() {
        return candidate;
    }
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() && !e.is_empty() => (s, format!(".{e}")),
        _ => (filename, String::new()),
    };
    let mut counter = 1u32;
    loop {
        let next = dir.join(format!("{stem} ({counter}){ext}"));
        if !next.exists() {
            return next;
        }
        counter += 1;
    }
}

/// True when `path` looks like a WhatsApp Web multi-file batch archive
/// (`WhatsApp Unknown ... .zip`, `WhatsApp Image ... .zip`, etc.) containing
/// at least one readable non-encrypted file.
pub fn is_whatsapp_batch_zip(path: &Path) -> bool {
    let is_zip_ext = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    if !is_zip_ext {
        return false;
    }
    let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = stem.to_ascii_lowercase();
    let wa_prefix = lower == "whatsapp"
        || lower.starts_with("whatsapp ")
        || lower.starts_with("whatsapp_")
        || lower.starts_with("whatsapp-");
    if !wa_prefix {
        return false;
    }
    let mut magic = [0u8; 4];
    let Ok(mut f) = File::open(path) else {
        return false;
    };
    if f.read_exact(&mut magic).is_err() || magic != LFH_SIG {
        return false;
    }
    drop(f);
    list_entries(path).is_ok_and(|entries| {
        entries
            .iter()
            .any(|e| !e.is_dir && !e.encrypted && matches!(e.method, 0 | 8))
    })
}

/// Safely extract all files flat into `dest_dir`, skipping junk metadata and
/// auto-renaming collisions without overwriting existing files.
pub fn extract_flat_to_dir(zip_path: &Path, dest_dir: &Path) -> Result<ExtractResult, String> {
    crate::downloads::validate_dir(dest_dir)?;
    let mut file = File::open(zip_path).map_err(|e| e.to_string())?;
    let entries = read_central_directory(&mut file)?;

    let mut extracted = Vec::new();
    let mut skipped = 0usize;
    let mut total_written: u64 = 0;

    for entry in entries {
        if entry.info.is_dir {
            continue;
        }
        let Some(flat_name) = sanitize_flat_name(&entry.info.name) else {
            continue;
        };
        if entry.info.encrypted || !matches!(entry.info.method, 0 | 8) {
            skipped += 1;
            continue;
        }
        let remaining = MAX_TOTAL_BYTES.saturating_sub(total_written);
        let limit = MAX_ENTRY_BYTES.min(remaining);
        if limit == 0 {
            cleanup_extracted(&extracted);
            return Err(tr("O conteúdo extraído do ZIP excede o limite de tamanho.").into_owned());
        }

        let target = unique_dest_path(dest_dir, &flat_name);
        let out_file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
            .map_err(|e| e.to_string())?;
        let mut writer = BufWriter::new(out_file);
        match stream_entry(&mut file, &entry, limit, &mut writer) {
            Ok(written) => {
                drop(writer);
                let final_path = crate::downloads::add_sniffed_extension(target);
                total_written += written;
                extracted.push(final_path);
            }
            Err(e) => {
                drop(writer);
                let _ = std::fs::remove_file(&target);
                cleanup_extracted(&extracted);
                return Err(e);
            }
        }
    }

    if extracted.is_empty() {
        return Err(tr("O arquivo ZIP não contém arquivos válidos para extrair.").into_owned());
    }
    Ok(ExtractResult { extracted, skipped })
}

fn cleanup_extracted(paths: &[PathBuf]) {
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use flate2::write::DeflateEncoder;
    use flate2::Compression;

    pub(crate) fn build_test_zip(entries: &[(&str, &[u8], bool)]) -> Vec<u8> {
        let mut out = Vec::new();
        struct Rec {
            name: Vec<u8>,
            offset: u32,
            method: u16,
            comp: u32,
            uncomp: u32,
        }
        let mut recs = Vec::new();

        for (name, data, deflate) in entries {
            let offset = out.len() as u32;
            let name_bytes = name.as_bytes().to_vec();
            let (method, payload) = if *deflate {
                let mut enc = DeflateEncoder::new(Vec::new(), Compression::default());
                enc.write_all(data).unwrap();
                (8u16, enc.finish().unwrap())
            } else {
                (0u16, data.to_vec())
            };
            let comp = payload.len() as u32;
            let uncomp = data.len() as u32;

            out.extend_from_slice(&LFH_SIG);
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&(1u16 << 11).to_le_bytes()); // UTF-8
            out.extend_from_slice(&method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // time
            out.extend_from_slice(&0u16.to_le_bytes()); // date
            out.extend_from_slice(&0u32.to_le_bytes()); // crc
            out.extend_from_slice(&comp.to_le_bytes());
            out.extend_from_slice(&uncomp.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(&name_bytes);
            out.extend_from_slice(&payload);

            recs.push(Rec {
                name: name_bytes,
                offset,
                method,
                comp,
                uncomp,
            });
        }

        let cd_offset = out.len() as u32;
        for r in &recs {
            out.extend_from_slice(&CD_SIG);
            out.extend_from_slice(&20u16.to_le_bytes()); // made by
            out.extend_from_slice(&20u16.to_le_bytes()); // needed
            out.extend_from_slice(&(1u16 << 11).to_le_bytes());
            out.extend_from_slice(&r.method.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&r.comp.to_le_bytes());
            out.extend_from_slice(&r.uncomp.to_le_bytes());
            out.extend_from_slice(&(r.name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra
            out.extend_from_slice(&0u16.to_le_bytes()); // comment
            out.extend_from_slice(&0u16.to_le_bytes()); // disk
            out.extend_from_slice(&0u16.to_le_bytes()); // int attr
            out.extend_from_slice(&0u32.to_le_bytes()); // ext attr
            out.extend_from_slice(&r.offset.to_le_bytes());
            out.extend_from_slice(&r.name);
        }
        let cd_size = out.len() as u32 - cd_offset;
        let count = recs.len() as u16;
        out.extend_from_slice(&EOCD_SIG);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("zeph-arch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn extracts_stored_and_deflated_entries_flat_with_dedup_and_traversal_defense() {
        let d = scratch_dir("extract");
        let zip_path = d.join("WhatsApp Unknown 2026-12-07 at 01.00.00.zip");
        let dest = d.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        // Existing file to verify non-overwriting dedup
        std::fs::write(dest.join("notes.txt"), b"existing").unwrap();

        let bytes = build_test_zip(&[
            ("subdir/", b"", false),
            ("__MACOSX/._notes.txt", b"junk", false),
            (".DS_Store", b"junk", false),
            ("../../evil/notes.txt", b"from zip", true),
            ("folder/CON.txt", b"reserved", true),
            ("photo.jpg.jpeg", b"JPEGDATA", false),
        ]);
        std::fs::write(&zip_path, &bytes).unwrap();

        assert!(is_whatsapp_batch_zip(&zip_path));
        let res = extract_flat_to_dir(&zip_path, &dest).unwrap();
        assert_eq!(res.skipped, 0);
        assert_eq!(res.extracted.len(), 3);

        assert_eq!(std::fs::read(dest.join("notes.txt")).unwrap(), b"existing");
        assert_eq!(
            std::fs::read(dest.join("notes (1).txt")).unwrap(),
            b"from zip"
        );
        assert_eq!(std::fs::read(dest.join("_CON.txt")).unwrap(), b"reserved");
        assert_eq!(std::fs::read(dest.join("photo.jpg")).unwrap(), b"JPEGDATA");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn batch_zip_detection_ignores_user_archives_and_invalid_files() {
        let d = scratch_dir("detect");
        let valid_bytes = build_test_zip(&[("a.txt", b"hello", true)]);

        let wa_zip = d.join("WhatsApp Image 2026-12-07 at 01.05.00 (1).zip");
        std::fs::write(&wa_zip, &valid_bytes).unwrap();
        assert!(is_whatsapp_batch_zip(&wa_zip));

        let regular_zip = d.join("project-backup.zip");
        std::fs::write(&regular_zip, &valid_bytes).unwrap();
        assert!(!is_whatsapp_batch_zip(&regular_zip));

        let fake_wa = d.join("WhatsApp fake.zip");
        std::fs::write(&fake_wa, b"not actually a zip").unwrap();
        assert!(!is_whatsapp_batch_zip(&fake_wa));

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn read_entry_bytes_enforces_size_limit() {
        let d = scratch_dir("limit");
        let zip_path = d.join("sample.zip");
        let payload = vec![b'A'; 4096];
        std::fs::write(&zip_path, build_test_zip(&[("big.txt", &payload, true)])).unwrap();

        assert_eq!(
            read_entry_bytes(&zip_path, "big.txt", 4096).unwrap().len(),
            4096
        );
        assert!(read_entry_bytes(&zip_path, "big.txt", 1024).is_err());

        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn read_entries_matching_skips_oversized_entry_without_dropping_others() {
        let d = scratch_dir("partial");
        let zip_path = d.join("media.zip");
        let big = vec![b'X'; 4096];
        let small = b"PNGDATA";
        std::fs::write(
            &zip_path,
            build_test_zip(&[
                ("word/media/huge.png", &big, true),
                ("word/media/ok.png", small, true),
            ]),
        )
        .unwrap();

        let got = read_entries_matching(&zip_path, |n| n.starts_with("word/media/"), 1024).unwrap();
        assert!(!got.contains_key("word/media/huge.png"));
        assert_eq!(
            got.get("word/media/ok.png").map(Vec::as_slice),
            Some(&small[..])
        );

        let _ = std::fs::remove_dir_all(&d);
    }
}
