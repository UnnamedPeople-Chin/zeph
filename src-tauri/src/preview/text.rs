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

// High bytes from the WHATWG windows-1251 and windows-1256 encoding indexes.
const CP1251: [u16; 128] = [
    0x0402, 0x0403, 0x201a, 0x0453, 0x201e, 0x2026, 0x2020, 0x2021, 0x20ac, 0x2030, 0x0409, 0x2039,
    0x040a, 0x040c, 0x040b, 0x040f, 0x0452, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x0098, 0x2122, 0x0459, 0x203a, 0x045a, 0x045c, 0x045b, 0x045f, 0x00a0, 0x040e, 0x045e, 0x0408,
    0x00a4, 0x0490, 0x00a6, 0x00a7, 0x0401, 0x00a9, 0x0404, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x0407,
    0x00b0, 0x00b1, 0x0406, 0x0456, 0x0491, 0x00b5, 0x00b6, 0x00b7, 0x0451, 0x2116, 0x0454, 0x00bb,
    0x0458, 0x0405, 0x0455, 0x0457, 0x0410, 0x0411, 0x0412, 0x0413, 0x0414, 0x0415, 0x0416, 0x0417,
    0x0418, 0x0419, 0x041a, 0x041b, 0x041c, 0x041d, 0x041e, 0x041f, 0x0420, 0x0421, 0x0422, 0x0423,
    0x0424, 0x0425, 0x0426, 0x0427, 0x0428, 0x0429, 0x042a, 0x042b, 0x042c, 0x042d, 0x042e, 0x042f,
    0x0430, 0x0431, 0x0432, 0x0433, 0x0434, 0x0435, 0x0436, 0x0437, 0x0438, 0x0439, 0x043a, 0x043b,
    0x043c, 0x043d, 0x043e, 0x043f, 0x0440, 0x0441, 0x0442, 0x0443, 0x0444, 0x0445, 0x0446, 0x0447,
    0x0448, 0x0449, 0x044a, 0x044b, 0x044c, 0x044d, 0x044e, 0x044f,
];
const CP1256: [u16; 128] = [
    0x20ac, 0x067e, 0x201a, 0x0192, 0x201e, 0x2026, 0x2020, 0x2021, 0x02c6, 0x2030, 0x0679, 0x2039,
    0x0152, 0x0686, 0x0698, 0x0688, 0x06af, 0x2018, 0x2019, 0x201c, 0x201d, 0x2022, 0x2013, 0x2014,
    0x06a9, 0x2122, 0x0691, 0x203a, 0x0153, 0x200c, 0x200d, 0x06ba, 0x00a0, 0x060c, 0x00a2, 0x00a3,
    0x00a4, 0x00a5, 0x00a6, 0x00a7, 0x00a8, 0x00a9, 0x06be, 0x00ab, 0x00ac, 0x00ad, 0x00ae, 0x00af,
    0x00b0, 0x00b1, 0x00b2, 0x00b3, 0x00b4, 0x00b5, 0x00b6, 0x00b7, 0x00b8, 0x00b9, 0x061b, 0x00bb,
    0x00bc, 0x00bd, 0x00be, 0x061f, 0x06c1, 0x0621, 0x0622, 0x0623, 0x0624, 0x0625, 0x0626, 0x0627,
    0x0628, 0x0629, 0x062a, 0x062b, 0x062c, 0x062d, 0x062e, 0x062f, 0x0630, 0x0631, 0x0632, 0x0633,
    0x0634, 0x0635, 0x0636, 0x00d7, 0x0637, 0x0638, 0x0639, 0x063a, 0x0640, 0x0641, 0x0642, 0x0643,
    0x00e0, 0x0644, 0x00e2, 0x0645, 0x0646, 0x0647, 0x0648, 0x00e7, 0x00e8, 0x00e9, 0x00ea, 0x00eb,
    0x0649, 0x064a, 0x00ee, 0x00ef, 0x064b, 0x064c, 0x064d, 0x064e, 0x00f4, 0x064f, 0x0650, 0x00f7,
    0x0651, 0x00f9, 0x0652, 0x00fb, 0x00fc, 0x200e, 0x200f, 0x06d2,
];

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
    /// Whether `\caps` and `\scaps` are on.
    caps: [bool; 2],
    /// Whether `\strike` and `\striked` are on.
    strike: [bool; 2],
    /// Characters after `\u` that stand in for readers without Unicode.
    fallback: usize,
}

struct RtfFont {
    index: usize,
    name: String,
    code_page: Option<usize>,
}

#[derive(Default)]
struct Rtf {
    blocks: Vec<DocBlock>,
    runs: Vec<DocRun>,
    fonts: Vec<RtfFont>,
    default_font: Option<usize>,
    code_page: usize,
    colors: Vec<String>,
    rgb: [u8; 3],
    page: [f32; 6],
}

impl Rtf {
    fn decode_byte(&self, state: &State, byte: u8) -> char {
        if byte.is_ascii() {
            return char::from(byte);
        }
        let code_page = state
            .font
            .or(self.default_font)
            .and_then(|n| self.fonts.iter().find(|font| font.index == n))
            .and_then(|font| font.code_page)
            .unwrap_or(self.code_page);
        let index = usize::from(byte - 0x80);
        let code = match code_page {
            1251 => CP1251[index],
            1256 => CP1256[index],
            _ => return cp1252(byte),
        };
        char::from_u32(u32::from(code)).unwrap_or(char::REPLACEMENT_CHARACTER)
    }

    fn text(&mut self, s: &State, text: &str) {
        if s.skip || s.hidden || text.is_empty() {
            return;
        }
        let mut run = s.run.clone();
        let font = s
            .font
            .and_then(|n| self.fonts.iter().find(|f| f.index == n));
        run.font = font.and_then(|f| font_name(&f.name));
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

/// Every kind of underline, all shown as a plain line. `\ulnone` ends it and `\ulc`
/// only sets its colour.
const UNDERLINES: [&str; 17] = [
    "ul",
    "uld",
    "uldash",
    "uldashd",
    "uldashdd",
    "uldb",
    "ulhwave",
    "ulldash",
    "ulth",
    "ulthd",
    "ulthdash",
    "ulthdashd",
    "ulthdashdd",
    "ulthldash",
    "ululdbwave",
    "ulw",
    "ulwave",
];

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
        code_page: 1252,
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
    let mut to_skip = 0usize;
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
                // A brace ends the replacement text, even when it is short.
                to_skip = 0;
            }
            b'}' => {
                to_skip = 0;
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
                        rtf.text(&s, &rtf.decode_byte(&s, v).to_string());
                    }
                    continue;
                }
                if !c.is_ascii_alphabetic() {
                    i += 1;
                    if to_skip > 0 {
                        to_skip -= 1;
                        continue;
                    }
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
                // \bin takes its data along, and another \u is the next character.
                if to_skip > 0 && word != "bin" && word != "u" {
                    // Word keeps the space after a skipped control word as text.
                    to_skip -= 1;
                    continue;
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
                    "bin" => {
                        i = i.saturating_add(index);
                        to_skip = to_skip.saturating_sub(1);
                    }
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
                    "emspace" => rtf.text(&s, "\u{2003}"),
                    "enspace" => rtf.text(&s, "\u{2002}"),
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
                    _ if UNDERLINES.contains(&word) => s.run.underline = on,
                    "ulnone" => s.run.underline = false,
                    "strike" | "striked" => {
                        // Single and double lines each have their own switch.
                        s.strike[usize::from(word == "striked")] = on;
                        s.run.strike = s.strike.contains(&true);
                    }
                    "caps" | "scaps" => {
                        // Each has its own switch, and all caps win over small ones.
                        s.caps[usize::from(word == "scaps")] = on;
                        s.run.caps = match s.caps {
                            [true, _] => Some("all"),
                            [_, true] => Some("small"),
                            _ => None,
                        };
                    }
                    "super" => s.run.vert = Some("super"),
                    "sub" => s.run.vert = Some("sub"),
                    "nosupersub" => s.run.vert = None,
                    "fs" => s.run.size_pt = Some((index as f32 / 2.0).clamp(1.0, 200.0)),
                    "ansicpg" if !s.skip => rtf.code_page = index,
                    "deff" if !s.skip => rtf.default_font = Some(index),
                    "f" if table == "font" => rtf.fonts.push(RtfFont {
                        index,
                        name: String::new(),
                        code_page: None,
                    }),
                    "fcharset" if table == "font" => {
                        if let Some(font) = rtf.fonts.last_mut() {
                            font.code_page = match n {
                                Some(0) => Some(1252),
                                Some(178) => Some(1256),
                                Some(204) => Some(1251),
                                _ => None,
                            };
                        }
                    }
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
                        s.caps = [false; 2];
                        s.strike = [false; 2];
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
                    f.name.push(cp1252(b));
                }
            }
            _ => rtf.text(&s, &rtf.decode_byte(&s, b).to_string()),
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
    fn rtf_arabic_and_cyrillic_document_code_pages() {
        assert_eq!(
            rtf_text(br"{\rtf1\ansi\ansicpg1256{\fonttbl{\f0\fcharset178 Arial;}}\f0 \'e3\'d1\'cd\'c8\'c7}"),
            "مرحبا"
        );
        assert_eq!(
            rtf_text(br"{\rtf1\ansi\ansicpg1251 \'cf\'f0\'e8\'e2\'e5\'f2}"),
            "Привет"
        );
    }

    #[test]
    fn rtf_font_charset_overrides_the_document_within_its_group() {
        let data = br"{\rtf1\ansi\ansicpg1252{\fonttbl{\f1\fcharset178 Arial;}{\f2\fcharset204 Arial;}}\'cf{\f2\'cf{\f1\'e3}\'cf}\'cf}";
        assert_eq!(rtf_text(data), "ÏПمПÏ");
    }

    #[test]
    fn rtf_default_font_is_restored_by_plain_and_unicode_fallback_is_skipped() {
        let data = br"{\rtf1\ansi\ansicpg1252\deff1{\fonttbl{\f1\fcharset204 Arial;}{\f2\fcharset178 Arial;}}\'cf\f2\'e3\plain\u1055\'cf\'f0}";
        assert_eq!(rtf_text(data), "ПمПр");
        assert_eq!(rtf_text(br"{\rtf1\ansi\ansicpg9999 \'80}"), "€");
    }

    #[test]
    fn rtf_literal_and_escaped_bytes_use_the_same_code_page() {
        let data = b"{\\rtf1\\ansi\\ansicpg1251 \xcf\\'f0\xe8\\'e2\xe5\\'f2}";
        assert_eq!(rtf_text(data), "Привет");
    }

    #[test]
    fn rtf_preserves_em_and_en_spaces_between_words() {
        assert_eq!(
            rtf_text(br"{\rtf1 one\emspace two\enspace three}"),
            "one\u{2003}two\u{2002}three"
        );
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
    fn rtf_unicode_fallback_skips_control_words_and_symbols() {
        assert_eq!(rtf_text(br"{\rtf1 A \u8211\endash B}"), "A – B");
        assert_eq!(rtf_text(br"{\rtf1 A \u8211 \endash B}"), "A – B");
        assert_eq!(rtf_text(br"{\rtf1 A\u160\~B}"), "A\u{a0}B");
        assert_eq!(rtf_text(br"{\rtf1 A\u8209\_B}"), "A\u{2011}B");
        assert_eq!(rtf_text(br"{\rtf1 A\u173\-B}"), "A\u{ad}B");
        assert_eq!(rtf_text(br"{\rtf1 A\u92\\B}"), "A\\B");
        assert_eq!(rtf_text(br"{\rtf1 A \u8211\'96 B}"), "A – B");
        assert_eq!(rtf_text(br"{\rtf1 \uc0\u8211\endash}"), "––");
        assert_eq!(
            rtf_text(br"{\rtf1 {\uc0\u8211\endash}\u8211\endash B}"),
            "––– B"
        );
        assert_eq!(rtf_text(br"{\rtf1 A\uc2\u8211\endash\emdash B}"), "A– B");
        assert_eq!(
            rtf_text(br"{\rtf1 seen \v \u8211\endash\v0 end}"),
            "seen end"
        );

        // Word skips any control word as one fallback character and keeps its trailing space.
        let doc = parse_rtf(br"{\rtf1 \b A\u8211\b0 B}").unwrap();
        let DocBlock::Paragraph(p) = &doc.blocks[0] else {
            panic!("expected paragraph");
        };
        let text: String = p.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(text, "A– B");
        assert!(p.runs.iter().all(|r| r.bold));
    }

    #[test]
    fn rtf_unicode_fallback_ends_at_a_brace() {
        let doc = parse_rtf(br"{\rtf1 A{\b\u8211}\par B}").unwrap();
        let paragraphs = doc
            .blocks
            .iter()
            .filter(|b| matches!(b, DocBlock::Paragraph(_)));
        assert_eq!(paragraphs.count(), 2, "the line break is kept");
        assert_eq!(rtf_text(br"{\rtf1 {A\u8211}\endash B}"), "A––B");
        assert_eq!(rtf_text(br"{\rtf1 A\u8211{\endash B}}"), "A––B");
    }

    #[test]
    fn rtf_unicode_fallback_skips_bin_data_as_one_character() {
        assert_eq!(rtf_text(br"{\rtf1 A\u8211\bin3 }{\B}"), "A–B");
        assert_eq!(rtf_text(br"{\rtf1 A\uc2\u8211\bin3 }{\?B}"), "A–B");
    }

    #[test]
    fn rtf_unicode_emoji_without_a_fallback_stays_whole() {
        assert_eq!(rtf_text(br"{\rtf1 A\u-10179\u-8704?B}"), "A😀B");
        assert_eq!(rtf_text(br"{\rtf1 A\u-10179\u-8704}"), "A😀");
    }

    /// The text and capitals of each run, without the line ends.
    fn rtf_caps(bytes: &[u8]) -> Vec<(String, Option<&'static str>)> {
        let doc = parse_rtf(bytes).unwrap();
        let mut runs = Vec::new();
        for block in &doc.blocks {
            if let DocBlock::Paragraph(p) = block {
                runs.extend(p.runs.iter().map(|r| (r.text.clone(), r.caps)));
            }
        }
        runs
    }

    #[test]
    fn rtf_all_caps_and_small_caps_are_marked() {
        let run = |text: &str, caps| (text.to_string(), caps);
        assert_eq!(
            rtf_caps(br"{\rtf1 {\caps all caps}{\scaps small caps} none}"),
            [
                run("all caps", Some("all")),
                run("small caps", Some("small")),
                run(" none", None),
            ],
            "the letters stay as written, and the group ends it"
        );
        assert_eq!(
            rtf_caps(br"{\rtf1 \caps on \caps0 off \scaps on \scaps0 off \caps1 on\plain  off}"),
            [
                run("on ", Some("all")),
                run("off ", None),
                run("on ", Some("small")),
                run("off ", None),
                run("on", Some("all")),
                run(" off", None),
            ]
        );
        assert_eq!(
            rtf_caps(br"{\rtf1 \scaps\caps both \caps0 small \caps\scaps0 all\plain\scaps0  none}"),
            [
                run("both ", Some("all")),
                run("small ", Some("small")),
                run("all", Some("all")),
                run(" none", None),
            ],
            "each kind has its own switch"
        );
    }

    #[test]
    fn rtf_every_kind_of_underline_and_strikethrough_is_shown() {
        // The text, underline and strikethrough of each run of the first paragraph.
        let runs = |rtf: &str| -> Vec<(String, bool, bool)> {
            let doc = parse_rtf(rtf.as_bytes()).unwrap();
            let DocBlock::Paragraph(p) = &doc.blocks[0] else {
                panic!("the text is a paragraph");
            };
            let look = |r: &DocRun| (r.text.clone(), r.underline, r.strike);
            p.runs.iter().map(look).collect()
        };
        let run = |text: &str, underline, strike| (text.to_string(), underline, strike);
        for word in UNDERLINES {
            assert_eq!(
                runs(&format!(
                    r"{{\rtf1 {{\{word} group}} \{word} on\{word}0  off \{word} on\ulnone  off \{word} on\plain  off}}"
                )),
                [
                    run("group", true, false),
                    run(" ", false, false),
                    run("on", true, false),
                    run(" off ", false, false),
                    run("on", true, false),
                    run(" off ", false, false),
                    run("on", true, false),
                    run(" off", false, false),
                ],
                "{word}"
            );
        }
        assert_eq!(
            runs(r"{\rtf1 \striked1 struck\striked0  not \strike one\strike0  not}"),
            [
                run("struck", false, true),
                run(" not ", false, false),
                run("one", false, true),
                run(" not", false, false),
            ]
        );
        assert_eq!(
            runs(r"{\rtf1 \strike\striked0 one\strike0\striked  two\plain\strike0  not}"),
            [run("one two", false, true), run(" not", false, false)],
            "one kind does not end the other"
        );
        assert_eq!(
            runs(r"{\rtf1 \ulc2 only a colour}"),
            [run("only a colour", false, false)]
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
