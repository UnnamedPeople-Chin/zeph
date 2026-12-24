//! Text files in whatever encoding they come, and RTF as a document.

use super::docx::{DocBlock, DocParagraph, DocxDocument, PageSetup};
use super::docx_props::{font_family, font_name, DocRun};

/// The part of Windows-1252 that differs from Latin-1.
const CP1252: [char; 32] = [
    '€', '\u{81}', '‚', 'ƒ', '„', '…', '†', '‡', 'ˆ', '‰', 'Š', '‹', 'Œ', '\u{8d}', 'Ž', '\u{8f}',
    '\u{90}', '‘', '’', '“', '”', '•', '–', '—', '˜', '™', 'š', '›', 'œ', '\u{9d}', 'ž', 'Ÿ',
];

fn cp1252(b: u8) -> char {
    match b {
        0x80..=0x9F => CP1252[usize::from(b - 0x80)],
        _ => char::from(b),
    }
}

fn utf16(bytes: &[u8], big: bool) -> String {
    let units = bytes.as_chunks::<2>().0.iter().map(|p| {
        if big {
            u16::from_be_bytes(*p)
        } else {
            u16::from_le_bytes(*p)
        }
    });
    char::decode_utf16(units)
        .map(|c| c.unwrap_or('\u{FFFD}'))
        .collect()
}

/// Text from a file. `cut` says the bytes end in the middle of it.
pub fn decode(bytes: &[u8], cut: bool) -> String {
    match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => {
            let text = String::from_utf8_lossy(rest);
            // Only the last character was cut in two.
            let whole = text.strip_suffix('\u{FFFD}').filter(|_| cut);
            return whole.unwrap_or(&text).to_string();
        }
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, false),
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, true),
        _ => {}
    }
    // Plain text has no zero bytes, but UTF-16 without a mark is full of them.
    let start = &bytes[..bytes.len().min(512)];
    let zeros = |odd: usize| {
        let half = start.iter().skip(odd).step_by(2);
        half.filter(|b| **b == 0).count() * 3 > start.len()
    };
    match (zeros(1), zeros(0)) {
        (true, false) => return utf16(bytes, false),
        (false, true) => return utf16(bytes, true),
        _ => {}
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        // Only the last character was cut in two.
        Err(e) if cut && e.error_len().is_none() => {
            String::from_utf8_lossy(&bytes[..e.valid_up_to()]).into_owned()
        }
        Err(_) => bytes.iter().map(|b| cp1252(*b)).collect(),
    }
}

// ----------------------------------------------------------------------- RTF

#[derive(Clone, Default)]
struct State {
    run: DocRun,
    font: Option<usize>,
    align: Option<&'static str>,
    left: f32,
    first: f32,
    before: f32,
    after: f32,
    /// Inside a group whose text is not part of the page.
    skip: bool,
    hidden: bool,
    /// Characters after `\u` that stand in for readers without Unicode.
    fallback: usize,
}

#[derive(Default)]
struct Rtf {
    blocks: Vec<DocBlock>,
    runs: Vec<DocRun>,
    fonts: Vec<(usize, String)>,
    colors: Vec<String>,
    rgb: [u8; 3],
    page: [f32; 6],
}

impl Rtf {
    fn text(&mut self, s: &State, text: &str) {
        if s.skip || s.hidden || text.is_empty() {
            return;
        }
        let mut run = s.run.clone();
        let font = s.font.and_then(|n| self.fonts.iter().find(|f| f.0 == n));
        run.font = font.and_then(|f| font_name(&f.1));
        run.font_family = run.font.as_deref().map(font_family);
        run.text = text.to_string();
        match self.runs.last_mut() {
            Some(last) if last.same_look(&run) => last.text.push_str(text),
            _ => self.runs.push(run),
        }
    }

    fn end_paragraph(&mut self, s: &State) {
        let mut p = DocParagraph::default();
        p.align = s.align;
        p.left_pt = s.left;
        p.first_pt = s.first;
        p.before_pt = s.before;
        p.after_pt = s.after;
        p.mark_pt = s.run.size_pt;
        p.runs = std::mem::take(&mut self.runs);
        self.blocks.push(DocBlock::Paragraph(p));
    }
}

/// Groups that describe the document instead of being in it.
const HIDDEN: [&str; 18] = [
    "stylesheet",
    "info",
    "pict",
    "header",
    "footer",
    "headerl",
    "headerr",
    "headerf",
    "footerl",
    "footerr",
    "footerf",
    "footnote",
    "listtable",
    "listoverridetable",
    "generator",
    "fldinst",
    "object",
    "themedata",
];

/// Reads the formatting people see: paragraphs, alignment, fonts and colours.
pub fn parse_rtf(bytes: &[u8]) -> Result<DocxDocument, String> {
    if !bytes.trim_ascii_start().starts_with(b"{\\rtf") {
        return Err("not RTF".into());
    }
    let mut rtf = Rtf {
        page: [612.0, 792.0, 72.0, 90.0, 72.0, 90.0],
        ..Default::default()
    };
    let mut s = State {
        fallback: 1,
        ..Default::default()
    };
    s.run.size_pt = Some(12.0);
    let mut stack: Vec<State> = Vec::new();
    let mut table = ""; // "font" or "color" while in one of those tables
    let mut table_depth = 0;
    let mut to_skip = 0;
    let mut high = None;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        i += 1;
        match b {
            b'{' => {
                if stack.len() > 500 {
                    return Err("RTF nested too deeply".into());
                }
                stack.push(s.clone());
            }
            b'}' => {
                if let Some(outer) = stack.pop() {
                    s = outer;
                }
                if stack.len() < table_depth {
                    table = "";
                }
            }
            b'\r' | b'\n' => {}
            b'\\' => {
                let Some(&c) = bytes.get(i) else { break };
                if c == b'\'' {
                    let hex = bytes.get(i + 1..i + 3).unwrap_or_default();
                    i += 3;
                    let code = std::str::from_utf8(hex).ok();
                    if to_skip > 0 {
                        to_skip -= 1;
                    } else if let Some(v) = code.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                        rtf.text(&s, &cp1252(v).to_string());
                    }
                    continue;
                }
                if !c.is_ascii_alphabetic() {
                    i += 1;
                    match c {
                        b'~' => rtf.text(&s, "\u{a0}"),
                        b'_' => rtf.text(&s, "\u{2011}"),
                        b'-' => rtf.text(&s, "\u{ad}"),
                        // "Skip this group if you do not know it."
                        b'*' => s.skip = true,
                        b'\r' | b'\n' => rtf.end_paragraph(&s),
                        _ => rtf.text(&s, &char::from(c).to_string()),
                    }
                    continue;
                }
                let start = i;
                while bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
                    i += 1;
                }
                let word = std::str::from_utf8(&bytes[start..i]).unwrap_or_default();
                let number = i;
                if bytes.get(i) == Some(&b'-') {
                    i += 1;
                }
                while bytes.get(i).is_some_and(u8::is_ascii_digit) {
                    i += 1;
                }
                let n = std::str::from_utf8(&bytes[number..i]).unwrap_or_default();
                let n: Option<i32> = n.parse().ok();
                if bytes.get(i) == Some(&b' ') {
                    i += 1;
                }
                let on = n != Some(0);
                let pt = n.unwrap_or(0) as f32 / 20.0;
                let index = n.unwrap_or(0).max(0) as usize;
                match word {
                    "fonttbl" | "colortbl" => {
                        table = if word == "fonttbl" { "font" } else { "color" };
                        table_depth = stack.len();
                        s.skip = true;
                    }
                    "bin" => i = i.saturating_add(index),
                    _ if HIDDEN.contains(&word) => s.skip = true,
                    "red" | "green" | "blue" if table == "color" => {
                        let at = ["red", "green", "blue"].iter().position(|w| *w == word);
                        rtf.rgb[at.unwrap_or(0)] = index.min(255) as u8;
                    }
                    "par" | "row" | "sect" => {
                        if !s.skip {
                            rtf.end_paragraph(&s);
                        }
                    }
                    "page" | "pagebb" if !s.skip => {
                        if !rtf.runs.is_empty() {
                            rtf.end_paragraph(&s);
                        }
                        rtf.blocks.push(DocBlock::PageBreak);
                    }
                    "line" => rtf.text(&s, "\n"),
                    "tab" | "cell" => rtf.text(&s, "\t"),
                    "emdash" => rtf.text(&s, "—"),
                    "endash" => rtf.text(&s, "–"),
                    "lquote" => rtf.text(&s, "‘"),
                    "rquote" => rtf.text(&s, "’"),
                    "ldblquote" => rtf.text(&s, "“"),
                    "rdblquote" => rtf.text(&s, "”"),
                    "bullet" => rtf.text(&s, "•"),
                    "uc" => s.fallback = index.min(10),
                    "u" => {
                        let unit = n.unwrap_or(0) as u16;
                        let units = match (high.take(), unit) {
                            (_, 0xD800..=0xDBFF) => {
                                high = Some(unit);
                                Vec::new()
                            }
                            (Some(h), 0xDC00..=0xDFFF) => vec![h, unit],
                            _ => vec![unit],
                        };
                        // Symbol fonts again: no letters, so a plain bullet.
                        let text = match unit {
                            0xF000..=0xF0FF => "•".to_string(),
                            _ => String::from_utf16_lossy(&units),
                        };
                        rtf.text(&s, &text);
                        to_skip = s.fallback;
                    }
                    "v" => s.hidden = on,
                    "b" => s.run.bold = on,
                    "i" => s.run.italic = on,
                    "ul" => s.run.underline = on,
                    "ulnone" => s.run.underline = false,
                    "strike" => s.run.strike = on,
                    "super" => s.run.vert = Some("super"),
                    "sub" => s.run.vert = Some("sub"),
                    "nosupersub" => s.run.vert = None,
                    "fs" => s.run.size_pt = Some((index as f32 / 2.0).clamp(1.0, 200.0)),
                    "f" if table == "font" => rtf.fonts.push((index, String::new())),
                    "f" => s.font = Some(index),
                    "cf" => {
                        let color = rtf.colors.get(index).cloned();
                        s.run.color = color.filter(|c| !c.is_empty());
                    }
                    "highlight" | "cb" => {
                        let color = rtf.colors.get(index).cloned();
                        s.run.highlight = color.filter(|c| !c.is_empty());
                    }
                    "plain" => {
                        s.run = DocRun {
                            size_pt: Some(12.0),
                            ..Default::default()
                        };
                        s.font = None;
                        s.hidden = false;
                    }
                    "pard" => {
                        s.align = None;
                        (s.left, s.first, s.before, s.after) = (0.0, 0.0, 0.0, 0.0);
                    }
                    "ql" => s.align = None,
                    "qc" => s.align = Some("center"),
                    "qr" => s.align = Some("right"),
                    "qj" => s.align = Some("justify"),
                    "li" => s.left = pt.clamp(0.0, 500.0),
                    "fi" => s.first = pt.clamp(-300.0, 300.0),
                    "sb" => s.before = pt.clamp(0.0, 200.0),
                    "sa" => s.after = pt.clamp(0.0, 200.0),
                    "paperw" => rtf.page[0] = pt.clamp(100.0, 2400.0),
                    "paperh" => rtf.page[1] = pt.clamp(100.0, 2400.0),
                    "margt" => rtf.page[2] = pt.clamp(0.0, 300.0),
                    "margr" => rtf.page[3] = pt.clamp(0.0, 300.0),
                    "margb" => rtf.page[4] = pt.clamp(0.0, 300.0),
                    "margl" => rtf.page[5] = pt.clamp(0.0, 300.0),
                    _ => {}
                }
            }
            _ if to_skip > 0 => to_skip -= 1,
            b';' if table == "color" => {
                let [r, g, b] = std::mem::take(&mut rtf.rgb);
                // The first entry is "automatic".
                rtf.colors.push(match rtf.colors.is_empty() {
                    true => String::new(),
                    false => format!("#{r:02X}{g:02X}{b:02X}"),
                });
            }
            _ if table == "font" => {
                if let Some(f) = rtf.fonts.last_mut().filter(|_| b != b';') {
                    f.1.push(cp1252(b));
                }
            }
            _ => rtf.text(&s, &cp1252(b).to_string()),
        }
    }
    if !rtf.runs.is_empty() {
        rtf.end_paragraph(&s);
    }
    let [width_pt, height_pt, top, right, bottom, left] = rtf.page;
    rtf.blocks.push(DocBlock::Section(PageSetup {
        width_pt,
        height_pt,
        margins: [top, right, bottom, left],
        header_pt: 35.4,
        footer_pt: 35.4,
        continuous: false,
    }));
    Ok(DocxDocument {
        blocks: rtf.blocks,
        default_size_pt: 12.0,
        default_tab_stop_pt: 36.0,
        ..Default::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_read_in_the_encoding_it_was_saved_in() {
        assert_eq!(decode("\u{FEFF}né".as_bytes(), false), "né");
        assert_eq!(decode(b"Andr\xe9 \x96 \x80", false), "André – €");
        assert_eq!(decode(b"\xff\xfeh\0i\0", false), "hi");
        assert_eq!(decode(b"\xfe\xff\0h\0i", false), "hi");
        assert_eq!(decode(b"h\0e\0l\0l\0o\0", false), "hello");
        assert_eq!(decode(b"caf\xc3", true), "caf", "cut in the middle");
        assert_eq!(decode(b"", false), "");
    }

    #[test]
    fn utf16_without_a_mark_can_hold_accents_and_dashes() {
        for text in ["café", "naïve — test"] {
            let units = || text.encode_utf16();
            let little: Vec<u8> = units().flat_map(u16::to_le_bytes).collect();
            let big: Vec<u8> = units().flat_map(u16::to_be_bytes).collect();
            assert_eq!(decode(&little, false), text);
            assert_eq!(decode(&big, false), text);
        }
    }

    #[test]
    fn marked_utf8_cut_in_the_middle_loses_only_the_cut_character() {
        assert_eq!(decode(b"\xef\xbb\xbfcaf\xc3", true), "caf");
        assert_eq!(decode(b"\xef\xbb\xbfcaf\xc3\xa9", true), "café");
        assert_eq!(decode(b"\xef\xbb\xbfcaf\xc3", false), "caf\u{FFFD}");
    }

    fn rtf_text(bytes: &[u8]) -> String {
        let doc = parse_rtf(bytes).unwrap();
        let DocBlock::Paragraph(p) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        p.runs.iter().map(|r| r.text.as_str()).collect()
    }

    #[test]
    fn rtf_hidden_group_restores_visibility() {
        assert_eq!(rtf_text(br"{\rtf1 seen {\v secret} end}"), "seen  end");
        assert_eq!(
            rtf_text(br"{\rtf1 \v secret{\v0 seen}secret\v0  end}"),
            "seen end"
        );
    }

    #[test]
    fn rtf_hidden_text_can_be_shown_again() {
        assert_eq!(rtf_text(br"{\rtf1 seen \v secret\v0 end}"), "seen end");
        assert_eq!(rtf_text(br"{\rtf1 seen \v secret\plain end}"), "seen end");
    }

    #[test]
    fn rtf_hidden_state_also_applies_to_escaped_text() {
        assert_eq!(
            rtf_text(br"{\rtf1 seen \v \u233?\tab\~\{\v0 end}"),
            "seen end"
        );
    }

    #[test]
    fn rtf_hidden_reset_does_not_expose_skipped_destinations() {
        assert_eq!(
            rtf_text(br"{\rtf1 seen {\*\unknown \v0 secret\plain hidden}end}"),
            "seen end"
        );
    }

    #[test]
    fn rtf_becomes_paragraphs_not_code() {
        let doc = parse_rtf(
            br"{\rtf1\ansi\paperw11906{\fonttbl{\f0\fswiss Arial;}{\f1 Times New Roman;}}{\colortbl;\red255\green0\blue0;}{\*\generator Word;}{\info{\title x}}
\pard\qc\f1\fs28\b Judul\b0\par\pard\f0\fs24 Halo \cf1 merah\cf0  \'e9 \u8211? \u-10179?\u-8704? selesai.\par}",
        )
        .unwrap();
        let DocBlock::Paragraph(title) = &doc.blocks[0] else {
            panic!("{:?}", doc.blocks[0]);
        };
        assert_eq!(title.align, Some("center"));
        assert!(title.runs[0].bold && title.runs[0].size_pt == Some(14.0));
        assert_eq!(title.runs[0].font.as_deref(), Some("Times New Roman"));
        assert_eq!(title.runs[0].font_family, Some("serif"));
        let DocBlock::Paragraph(body) = &doc.blocks[1] else {
            panic!("{:?}", doc.blocks[1]);
        };
        let text: String = body.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "Halo merah é – 😀 selesai.");
        assert_eq!(body.runs[1].color.as_deref(), Some("#FF0000"));
        assert!(matches!(&doc.blocks[2], DocBlock::Section(p) if p.width_pt == 595.3));
        assert!(parse_rtf(b"plain").is_err());
    }
}
