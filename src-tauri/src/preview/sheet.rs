//! Spreadsheets for the preview window: XLSX the way the sheet shows it, and CSV.

use super::colors::{parse_hex, tinted, to_hex, Palette};
use super::numfmt::{self, Locale};
use super::xml::Node;
use super::{parse_rels, Rels};
use crate::archive;
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const MAX_SHEETS: usize = 30;
pub const MAX_ROWS: usize = 2_000;
const MAX_COLS: usize = 100;
const MAX_SHEET_BYTES: usize = 64 * 1024 * 1024;
/// Empty rows are shown as they are, but not thousands of them.
const MAX_GAP: u32 = 100;

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SheetCell {
    #[serde(rename = "t", skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// `left`, `center` or `right`; numbers are right unless the file says so.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<&'static str>,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub wrap: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Columns and rows of a merged cell; the cells under it are `covered`.
    #[serde(skip_serializing_if = "is_zero")]
    pub cols: usize,
    #[serde(skip_serializing_if = "is_zero")]
    pub rows: usize,
    #[serde(skip_serializing_if = "is_false")]
    pub covered: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SheetRow {
    /// The number in front of the row in the spreadsheet.
    pub n: u32,
    pub cells: Vec<SheetCell>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SheetCol {
    pub name: String,
    /// In pixels, when the file sets one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SheetData {
    pub name: String,
    pub cols: Vec<SheetCol>,
    pub rows: Vec<SheetRow>,
    /// More rows or columns than are shown.
    pub truncated: bool,
}

/// `BC12` to column 54 and row 12.
fn cell_ref(text: &str) -> Option<(usize, u32)> {
    let digits = text.trim_start_matches(|c: char| c.is_ascii_alphabetic() || c == '$');
    let mut col = 0usize;
    for b in text[..text.len() - digits.len()]
        .bytes()
        .filter(|b| *b != b'$')
    {
        col = col * 26 + usize::from(b.to_ascii_uppercase() - b'A') + 1;
        if col > 20_000 {
            return None;
        }
    }
    let row = digits.trim_start_matches('$').parse().unwrap_or(0);
    Some((col.checked_sub(1)?, row))
}

fn col_name(mut col: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, char::from(b'A' + (col % 26) as u8));
        if col < 26 {
            return out;
        }
        col = col / 26 - 1;
    }
}

// -------------------------------------------------------------------- styles

#[derive(Debug, Clone, Default)]
struct Font {
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    color: Option<String>,
}

#[derive(Debug, Clone, Default)]
struct CellStyle {
    format: String,
    font: Font,
    fill: Option<String>,
    align: Option<&'static str>,
    wrap: bool,
}

/// The colours older files refer to by number.
pub(super) const INDEXED: &str = "000000FFFFFFFF000000FF000000FFFFFF00FF00FF00FFFF\
000000FFFFFFFF000000FF000000FFFFFF00FF00FF00FFFF\
800000008000000080808000800080008080C0C0C0808080\
9999FF993366FFFFCCCCFFFF660066FF80800066CCCCCCFF\
000080FF00FFFFFF0000FFFF8000808000000080800000FF\
00CCFFCCFFFFCCFFCCFFFF9999CCFFFF99CCCC99FFFFCC99\
3366FF33CCCC99CC00FFCC00FF9900FF6600666699969696\
00336633996600330033330099330099336633339933333333";

fn color(n: Option<&Node>, palette: &Palette) -> Option<String> {
    let n = n?;
    let base = if let Some(rgb) = n.attr("rgb") {
        parse_hex(rgb.get(rgb.len().checked_sub(6)?..)?)?
    } else if let Some(theme) = n.attr("theme") {
        let names = [
            "lt1", "dk1", "lt2", "dk2", "accent1", "accent2", "accent3", "accent4", "accent5",
            "accent6", "hlink", "folHlink",
        ];
        palette.named(names.get(theme.parse::<usize>().ok()?)?)?
    } else {
        let i = n.attr("indexed")?.parse::<usize>().ok()? * 6;
        parse_hex(INDEXED.get(i..i + 6)?)?
    };
    Some(to_hex(tinted(base, n.num("tint").unwrap_or(0.0))))
}

fn read_styles(xml: &[u8], palette: &Palette, locale: &Locale) -> Vec<CellStyle> {
    let Ok(root) = Node::parse(xml) else {
        return Vec::new();
    };
    let list = |name: &str| {
        root.path(&["styleSheet", name])
            .map(|n| &n.kids[..])
            .unwrap_or_default()
    };
    let index = |n: &Node, key: &str| n.attr(key).and_then(|v| v.parse::<usize>().ok());
    let formats: BTreeMap<usize, &str> = list("numFmts")
        .iter()
        .filter_map(|n| Some((index(n, "numFmtId")?, n.attr("formatCode")?)))
        .collect();
    let fonts: Vec<Font> = list("fonts")
        .iter()
        .map(|n| Font {
            bold: n.on("b").unwrap_or(false),
            italic: n.on("i").unwrap_or(false),
            // `u` names the kind of line (`double`, `none`); every kind is drawn as one.
            underline: n.on("u").unwrap_or(false),
            strike: n.on("strike").unwrap_or(false),
            // The normal text colour is left to the window's own theme.
            color: color(n.kid("color"), palette).filter(|c| c != "#000000"),
        })
        .collect();
    let fills: Vec<Option<String>> = list("fills")
        .iter()
        .map(|n| {
            let p = n.kid("patternFill")?;
            let solid = p.attr("patternType") == Some("solid");
            color(p.kid("fgColor"), palette).filter(|_| solid)
        })
        .collect();
    list("cellXfs")
        .iter()
        .map(|n| {
            let id = index(n, "numFmtId").unwrap_or(0);
            let align = n.kid("alignment");
            CellStyle {
                format: match formats.get(&id) {
                    Some(code) => code.to_string(),
                    None => numfmt::builtin(id as u32, locale),
                },
                font: index(n, "fontId")
                    .and_then(|i| fonts.get(i).cloned())
                    .unwrap_or_default(),
                fill: index(n, "fillId").and_then(|i| fills.get(i).cloned().flatten()),
                align: match align.and_then(|a| a.attr("horizontal")) {
                    Some("center" | "centerContinuous") => Some("center"),
                    Some("right") => Some("right"),
                    Some("left") => Some("left"),
                    _ => None,
                },
                wrap: align.is_some_and(|a| matches!(a.attr("wrapText"), Some("1" | "true"))),
            }
        })
        .collect()
}

// -------------------------------------------------------------------- sheets

/// The text of a cell, and what its parts say about the lines through and under it. A part
/// can have a font of its own, which then counts instead of the cell's.
#[derive(Debug, Clone, Default)]
struct CellText {
    text: String,
    own_fonts: Vec<(bool, bool)>,
    uses_cell_font: bool,
}

impl CellText {
    fn read(n: &Node) -> Self {
        let mut out = Self::default();
        for part in n.kids.iter().filter(|k| matches!(&*k.name, "t" | "r")) {
            let text = if &*part.name == "t" {
                Some(part)
            } else {
                part.kid("t")
            };
            let Some(text) = text.filter(|t| !t.text.is_empty()) else {
                continue;
            };
            out.text.push_str(&text.text);
            match part.kid("rPr") {
                Some(font) => out.own_fonts.push((
                    font.on("u").unwrap_or(false),
                    font.on("strike").unwrap_or(false),
                )),
                None => out.uses_cell_font = true,
            }
        }
        out
    }

    /// A line is drawn on the whole cell, so every part has to have it.
    fn write_to(&self, cell: &mut SheetCell) {
        cell.text.clone_from(&self.text);
        if !self.own_fonts.is_empty() {
            let only_own = !self.uses_cell_font;
            cell.underline = (only_own || cell.underline) && self.own_fonts.iter().all(|f| f.0);
            cell.strike = (only_own || cell.strike) && self.own_fonts.iter().all(|f| f.1);
        }
    }
}

fn read_strings(xml: &[u8]) -> Vec<CellText> {
    let root = Node::parse(xml).unwrap_or_default();
    let list = root.kids.last().map(|sst| &sst.kids[..]);
    list.unwrap_or_default()
        .iter()
        .map(CellText::read)
        .collect()
}

fn find(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let at = hay.get(from..)?.windows(needle.len());
    at.into_iter().position(|w| w == needle).map(|i| from + i)
}

/// Cuts a sheet after the rows that will be shown, before it becomes a tree.
fn first_rows(xml: &[u8]) -> (Cow<'_, [u8]>, bool) {
    let mut at = 0;
    for _ in 0..MAX_ROWS {
        match find(xml, b"</row>", at) {
            Some(i) => at = i + 6,
            None => return (xml.into(), false),
        }
    }
    let rest = find(xml, b"</sheetData>", at).unwrap_or(xml.len());
    if find(&xml[..rest], b"</row>", at).is_none() {
        return (xml.into(), false);
    }
    ([&xml[..at], &xml[rest..]].concat().into(), true)
}

struct Book {
    strings: Vec<CellText>,
    styles: Vec<CellStyle>,
    locale: Locale,
    from_1904: bool,
}

impl Book {
    fn cell(&self, n: &Node) -> SheetCell {
        let style = n.attr("s").and_then(|s| s.parse::<usize>().ok());
        let style = style.and_then(|i| self.styles.get(i));
        let mut out = SheetCell::default();
        if let Some(s) = style {
            out.align = s.align;
            out.bold = s.font.bold;
            out.italic = s.font.italic;
            out.underline = s.font.underline;
            out.strike = s.font.strike;
            out.color = s.font.color.clone();
            out.bg = s.fill.clone();
            out.wrap = s.wrap;
        }
        let raw = n.kid("v").map(|v| v.text.as_str());
        let Some(raw) = raw.filter(|v| !v.is_empty()) else {
            match (n.kid("is"), n.kid("f")) {
                (Some(text), _) => CellText::read(text).write_to(&mut out),
                // Never calculated by a spreadsheet program, so show what it is.
                (None, Some(f)) if !f.text.is_empty() => out.text = format!("={}", f.text),
                _ => {}
            }
            return out;
        };
        match n.attr("t").unwrap_or("n") {
            "s" => {
                let i = raw.parse::<usize>().ok();
                if let Some(text) = i.and_then(|i| self.strings.get(i)) {
                    text.write_to(&mut out);
                }
            }
            "b" => {
                out.text = if raw == "1" { "TRUE" } else { "FALSE" }.into();
                out.align = out.align.or(Some("center"));
            }
            "e" => {
                out.text = raw.to_string();
                out.align = out.align.or(Some("center"));
            }
            "n" => {
                let code = style.map_or("General", |s| &s.format);
                if let Ok(v) = raw.parse::<f64>() {
                    let (text, color) = numfmt::format(v, code, &self.locale, self.from_1904);
                    out.text = text;
                    out.color = color.or(out.color);
                } else {
                    out.text = raw.to_string();
                }
                out.align = out.align.or(Some("right"));
            }
            _ => out.text = raw.to_string(),
        }
        out
    }

    fn sheet(&self, name: String, xml: &[u8]) -> Result<SheetData, String> {
        let (xml, cut) = first_rows(xml);
        let mut truncated = cut;
        let root = Node::parse(&xml)?;
        let Some(root) = root.kid("worksheet") else {
            return Err("missing worksheet".into());
        };
        let on = |n: &Node, key: &str| matches!(n.attr(key), Some("1" | "true"));
        let kids = |n: Option<&'_ Node>| -> usize { n.map_or(0, |n| n.kids.len()) };

        let mut hidden_cols: HashSet<usize> = HashSet::new();
        let mut widths: BTreeMap<usize, f32> = BTreeMap::new();
        for c in root.kid("cols").map(|c| &c.kids[..]).unwrap_or_default() {
            let bound = |key: &str| c.attr(key).and_then(|v| v.parse::<usize>().ok());
            let (Some(min), Some(max)) = (bound("min"), bound("max")) else {
                continue;
            };
            for col in min.max(1)..=max.min(MAX_COLS) {
                if on(c, "hidden") {
                    hidden_cols.insert(col - 1);
                }
                // In characters of the normal font, about 7 pixels each.
                if let Some(w) = c.num("width") {
                    widths.insert(col - 1, (w * 7.0 + 5.0).clamp(20.0, 900.0));
                }
            }
        }

        let mut rows: BTreeMap<u32, BTreeMap<usize, SheetCell>> = BTreeMap::new();
        let data = root.kid("sheetData");
        let mut next_row = 1;
        let mut hidden_rows = HashSet::new();
        for r in data.map(|d| &d.kids[..]).unwrap_or_default() {
            let n = r.attr("r").and_then(|v| v.parse().ok()).unwrap_or(next_row);
            next_row = n + 1;
            if on(r, "hidden") {
                hidden_rows.insert(n);
            }
            let row = rows.entry(n).or_default();
            let mut next_col = 0;
            for c in r.kids.iter().filter(|c| &*c.name == "c") {
                let col = c.attr("r").and_then(cell_ref).map_or(next_col, |r| r.0);
                next_col = col + 1;
                let cell = self.cell(c);
                if cell == SheetCell::default() {
                    continue;
                }
                if col < MAX_COLS {
                    row.insert(col, cell);
                } else {
                    truncated |= !cell.text.is_empty();
                }
            }
        }
        // Rows that only carry formatting at the end are not content.
        let full = |r: &BTreeMap<usize, SheetCell>| r.values().any(|c| !c.text.is_empty());
        let last = rows.iter().rev().find(|(_, r)| full(r)).map(|(n, _)| *n);
        let last = last.unwrap_or(0);
        rows.retain(|n, _| *n <= last);

        let mut shown_rows: Vec<u32> = Vec::new();
        for n in rows.keys() {
            let before = shown_rows.last().map_or(0, |p| p + 1).max(1);
            let hidden_gap = hidden_rows.contains(n);
            if !hidden_gap && n - before.min(*n) <= MAX_GAP {
                shown_rows.extend((before..*n).filter(|m| !hidden_rows.contains(m)));
            }
            if !hidden_gap {
                shown_rows.push(*n);
            }
        }
        let mut merges = Vec::new();
        if kids(root.kid("mergeCells")) <= 20_000 {
            let list = root.kid("mergeCells").map(|m| &m.kids[..]);
            for m in list.unwrap_or_default() {
                let range = m.attr("ref").and_then(|r| r.split_once(':'));
                let Some((from, to)) = range else { continue };
                if let (Some(a), Some(b)) = (cell_ref(from), cell_ref(to)) {
                    merges.push((a, b));
                }
            }
        }
        let used = rows.values().filter(|r| full(r));
        let used = used.filter_map(|r| {
            let mut filled = r.iter().rev().filter(|(_, c)| !c.text.is_empty());
            filled.next().map(|(col, _)| *col)
        });
        let mut last_col = used.max().unwrap_or(0);
        let mut last_row = last;
        for ((col, row), (to, bottom)) in &merges {
            let has_text = rows.get(row).and_then(|r| r.get(col));
            if has_text.is_some_and(|c| !c.text.is_empty()) {
                last_col = last_col.max((*to).min(MAX_COLS - 1));
                if col <= to && !hidden_rows.contains(row) && !hidden_cols.contains(col) {
                    last_row = last_row.max(*bottom);
                }
            }
        }
        // A merge can cover rows omitted from sheetData. Never infer visibility
        // beyond the XML we read or expand a distant endpoint into a huge gap.
        if last_row > last {
            let mut end = last_row.min(last.saturating_add(MAX_GAP));
            if cut {
                end = end.min(next_row.saturating_sub(1));
            }
            truncated |= end < last_row;
            for n in last + 1..=end {
                if !hidden_rows.contains(&n) {
                    if shown_rows.len() >= MAX_ROWS {
                        truncated = true;
                        break;
                    }
                    shown_rows.push(n);
                }
            }
        }
        let shown_cols: Vec<usize> = (0..=last_col)
            .filter(|c| !hidden_cols.contains(c))
            .collect();

        for ((c1, r1), (c2, r2)) in merges {
            let first_col = shown_cols.partition_point(|c| *c < c1);
            let end_col = shown_cols.partition_point(|c| *c <= c2);
            let first_row = shown_rows.partition_point(|r| *r < r1);
            let end_row = shown_rows.partition_point(|r| *r <= r2);
            let (across, down) = (
                end_col.saturating_sub(first_col),
                end_row.saturating_sub(first_row),
            );
            if across * down < 2 {
                continue;
            }
            let mut top = rows.get_mut(&r1).and_then(|r| r.remove(&c1));
            for row in &shown_rows[first_row..end_row] {
                for col in &shown_cols[first_col..end_col] {
                    let cell = match top.take() {
                        Some(cell) => SheetCell {
                            cols: across,
                            rows: down,
                            ..cell
                        },
                        None if (*row, *col) == (shown_rows[first_row], shown_cols[first_col]) => {
                            SheetCell {
                                cols: across,
                                rows: down,
                                ..Default::default()
                            }
                        }
                        None => SheetCell {
                            covered: true,
                            ..Default::default()
                        },
                    };
                    rows.entry(*row).or_default().insert(*col, cell);
                }
            }
        }

        let rows = shown_rows
            .into_iter()
            .map(|n| {
                let mut cells: Vec<SheetCell> = match rows.get_mut(&n) {
                    Some(row) => shown_cols
                        .iter()
                        .map(|c| row.remove(c).unwrap_or_default())
                        .collect(),
                    None => Vec::new(),
                };
                while cells.last() == Some(&SheetCell::default()) {
                    cells.pop();
                }
                SheetRow { n, cells }
            })
            .collect::<Vec<_>>();
        let cols = if rows.is_empty() {
            Vec::new()
        } else {
            let col = |c: usize| SheetCol {
                name: col_name(c),
                width: widths.get(&c).copied(),
            };
            shown_cols.into_iter().map(col).collect()
        };
        Ok(SheetData {
            name,
            cols,
            rows,
            truncated,
        })
    }
}

pub fn parse_xlsx(path: &Path) -> Result<Vec<SheetData>, String> {
    let read = |name: &str| archive::read_entry_bytes(path, name, MAX_SHEET_BYTES);
    let workbook = Node::parse(&read("xl/workbook.xml")?)?;
    let workbook = workbook.kid("workbook").ok_or("missing workbook")?;
    let rels: Rels = read("xl/_rels/workbook.xml.rels")
        .map(|b| parse_rels(&b, "xl"))
        .unwrap_or_default();
    let part = |kind: &str, fallback: &str| {
        let mut targets = rels.targets.values();
        let found = targets.find(|t| t.rsplit('/').next().is_some_and(|f| f.starts_with(kind)));
        read(found.map_or(fallback, String::as_str)).ok()
    };
    let palette = part("theme", "xl/theme/theme1.xml")
        .map(|b| Palette::read(&b))
        .unwrap_or_default();
    let locale = Locale::system();
    let strings = part("sharedStrings", "xl/sharedStrings.xml")
        .map(|b| read_strings(&b))
        .unwrap_or_default();
    let props = workbook.kid("workbookPr");
    let book = Book {
        strings,
        styles: part("styles", "xl/styles.xml")
            .map(|b| read_styles(&b, &palette, &locale))
            .unwrap_or_default(),
        locale,
        from_1904: props.is_some_and(|p| matches!(p.attr("date1904"), Some("1" | "true"))),
    };

    let mut out = Vec::new();
    let mut error = None;
    let list = workbook.kid("sheets").map(|s| &s.kids[..]);
    for s in list.unwrap_or_default() {
        if matches!(s.attr("state"), Some("hidden" | "veryHidden")) || out.len() >= MAX_SHEETS {
            continue;
        }
        // A chart on a sheet of its own is not a worksheet and has no cells.
        let Some(target) = s.rel().and_then(|id| rels.targets.get(id)) else {
            continue;
        };
        if target.contains("chartsheet") {
            continue;
        }
        let name = s.attr("name").unwrap_or_default().to_string();
        match read(target).and_then(|xml| book.sheet(name, &xml)) {
            Ok(sheet) => out.push(sheet),
            Err(e) => error = Some(e),
        }
    }
    match (out.is_empty(), error) {
        (true, Some(e)) => Err(e),
        (true, None) => Err("missing worksheets".into()),
        _ => Ok(out),
    }
}

// ----------------------------------------------------------------------- CSV

/// Sample up to five nonblank records. A quoted field constrains the
/// delimiter at both its opening and closing boundary.
pub fn detect_csv_delimiter(raw: &str) -> char {
    let separators = [',', ';', '\t', '|'];
    let mut valid = [true; 4];
    let mut least = [usize::MAX; 4];
    let mut chars = raw.chars().peekable();
    for _ in 0..5 {
        let mut counts = [0; 4];
        let mut blank = true;
        let mut previous = '\n';
        'record: while let Some(c) = chars.next() {
            if matches!(c, '\r' | '\n') {
                if !blank {
                    break;
                }
                counts = [0; 4];
                previous = '\n';
                continue;
            }
            blank &= c.is_whitespace();
            if c == '"' && (previous == '\n' || separators.contains(&previous)) {
                // Only join lines if we find the closing quote. Otherwise a
                // literal quote or a preview cut could swallow the next row.
                let mut next_line = None;
                loop {
                    match chars.next() {
                        Some('"') if chars.peek() == Some(&'"') => {
                            chars.next();
                        }
                        Some('"') => break,
                        Some('\r' | '\n') if next_line.is_none() => next_line = Some(chars.clone()),
                        None => {
                            valid.fill(false);
                            if let Some(rest) = next_line {
                                chars = rest;
                            }
                            break 'record;
                        }
                        _ => {}
                    }
                }
                let next = chars.peek().copied().unwrap_or('\n');
                for (i, sep) in separators.iter().enumerate() {
                    valid[i] &= (previous == '\n' || previous == *sep)
                        && (matches!(next, '\r' | '\n') || next == *sep);
                }
            } else if c == '"' {
                // A mid-field quote is stray for every candidate. Compare widths.
                valid.fill(false);
            } else if let Some(i) = separators.iter().position(|&sep| sep == c) {
                counts[i] += 1;
            }
            previous = c;
        }
        if blank {
            break;
        }
        for (min, count) in least.iter_mut().zip(counts) {
            *min = (*min).min(count);
        }
    }

    // Prefer clean field boundaries, then width. Ties keep the earlier separator.
    let mut best = ((false, 0), ',');
    for (i, sep) in separators.into_iter().enumerate() {
        let score = (valid[i], least[i]);
        if score > best.0 {
            best = (score, sep);
        }
    }
    best.1
}

/// The rows, and whether there were more than `max_rows`.
pub fn parse_csv(raw: &str, delimiter: char, max_rows: usize) -> (Vec<Vec<String>>, bool) {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = raw.chars().peekable();
    while let Some(c) = chars.next() {
        if in_quotes {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    field.push('"');
                }
                '"' => in_quotes = false,
                _ => field.push(c),
            }
        } else if c == '"' && field.is_empty() {
            in_quotes = true;
        } else if c == delimiter {
            row.push(std::mem::take(&mut field));
        } else if c == '\r' || c == '\n' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            let blank = row.iter().all(String::is_empty);
            let row = std::mem::take(&mut row);
            if !blank {
                rows.push(row);
                if rows.len() >= max_rows {
                    return (rows, chars.any(|c| !c.is_whitespace()));
                }
            }
        } else {
            field.push(c);
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    (rows, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::build_test_zip;

    fn book(sheet: &str) -> Vec<SheetData> {
        let wb = br#"<workbook xmlns:r="x"><sheets><sheet name="Anggaran" r:id="rId1"/><sheet name="Rahasia" state="hidden" r:id="rId1"/></sheets></workbook>"#;
        let rels = br#"<Relationships><Relationship Id="rId1" Type="x/worksheet" Target="worksheets/sheet1.xml"/></Relationships>"#;
        let ss = br#"<sst><si><t>Item</t></si><si><r><t>To</t></r><r><t>tal</t></r><rPh><t>x</t></rPh></si></sst>"#;
        let styles = br#"<styleSheet><numFmts><numFmt numFmtId="164" formatCode="yyyy-mm-dd"/></numFmts><fonts><font/><font><b/><color rgb="FFFF0000"/></font><font><u/><strike/></font></fonts><fills><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="solid"><fgColor indexed="13"/></patternFill></fill></fills><cellXfs><xf/><xf numFmtId="164"/><xf numFmtId="9" fontId="1" fillId="1"><alignment horizontal="center"/></xf><xf fontId="2"/></cellXfs></styleSheet>"#;
        let path = std::env::temp_dir().join(format!(
            "zeph-sheet-{}-{:?}.xlsx",
            std::process::id(),
            std::thread::current().id()
        ));
        let zip = build_test_zip(&[
            ("xl/workbook.xml", wb.as_slice(), true),
            ("xl/_rels/workbook.xml.rels", rels.as_slice(), true),
            ("xl/sharedStrings.xml", ss.as_slice(), true),
            ("xl/styles.xml", styles.as_slice(), true),
            ("xl/worksheets/sheet1.xml", sheet.as_bytes(), true),
        ]);
        std::fs::write(&path, zip).unwrap();
        let out = parse_xlsx(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        out
    }

    fn texts(row: &SheetRow) -> Vec<&str> {
        row.cells.iter().map(|c| c.text.as_str()).collect()
    }

    #[test]
    fn a_sheet_keeps_its_rows_columns_and_formats() {
        let sheets = book(
            r#"<worksheet><cols><col min="2" max="2" hidden="1" width="9"/><col min="3" max="3" width="20"/></cols><sheetData>
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1"><v>9</v></c><c r="C1" t="s"><v>1</v></c></row>
<row r="4"><c r="A4" t="inlineStr"><is><t>Tinta &amp; tip</t></is></c><c r="C4" s="1"><v>46377</v></c></row>
<row r="5" hidden="1"><c r="A5"><v>1</v></c></row>
<row r="6"><c r="A6" s="2"><v>0.5</v></c><c r="C6"><f>SUM(A1:A2)</f></c><c r="D6" t="b"><v>1</v></c></row>
<row r="900"><c r="A900" t="e"><v>#REF!</v></c></row>
</sheetData></worksheet>"#,
        );
        assert_eq!(sheets.len(), 1, "hidden sheets stay hidden");
        let s = &sheets[0];
        assert_eq!((s.name.as_str(), s.truncated), ("Anggaran", false));
        let names: Vec<&str> = s.cols.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["A", "C", "D"]);
        assert_eq!(s.cols[1].width, Some(145.0));
        let numbers: Vec<u32> = s.rows.iter().map(|r| r.n).collect();
        assert_eq!(numbers, [1, 2, 3, 4, 6, 900]);
        assert_eq!(texts(&s.rows[0]), ["Item", "Total"]);
        assert_eq!(texts(&s.rows[3]), ["Tinta & tip", "2026-12-21"]);
        assert_eq!(texts(&s.rows[4]), ["50%", "=SUM(A1:A2)", "TRUE"]);
        let half = &s.rows[4].cells[0];
        assert!(half.bold && half.align == Some("center"));
        assert_eq!(half.color.as_deref(), Some("#FF0000"));
        assert_eq!(half.bg.as_deref(), Some("#FFFF00"));
    }

    #[test]
    fn underlined_and_struck_through_cells_keep_their_lines() {
        let styles = br#"<styleSheet><fonts><font/><font><u/></font><font><u val="double"/></font><font><u val="none"/></font><font><strike/></font><font><strike val="0"/></font><font><strike/><u/></font></fonts><cellXfs><xf/><xf fontId="1"/><xf fontId="2"/><xf fontId="3"/><xf fontId="4"/><xf fontId="5"/><xf fontId="6"/></cellXfs></styleSheet>"#;
        let lines: Vec<(bool, bool)> = read_styles(styles, &Palette::default(), &Locale::system())
            .iter()
            .map(|s| (s.font.underline, s.font.strike))
            .collect();
        assert_eq!(
            lines,
            [
                (false, false),
                (true, false),
                (true, false),
                (false, false),
                (false, true),
                (false, false),
                (true, true)
            ]
        );
        let sheets = book(
            r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c><c r="B1" s="3"><v>2</v></c></row></sheetData></worksheet>"#,
        );
        let cells = &sheets[0].rows[0].cells;
        assert!(!cells[0].underline && !cells[0].strike);
        assert!(cells[1].underline && cells[1].strike);
    }

    #[test]
    fn a_line_is_drawn_only_when_every_part_of_a_text_has_it() {
        // In the test book, style 3 is underlined and struck through.
        let lines = |style: &str, text: &str| {
            let xml = format!(
                r#"<worksheet><sheetData><row r="1"><c r="A1" s="{style}" t="inlineStr"><is>{text}</is></c></row></sheetData></worksheet>"#
            );
            let cell = &book(&xml)[0].rows[0].cells[0];
            (cell.underline, cell.strike)
        };
        let both = "<r><rPr><strike/><u/></rPr><t>Rp100</t></r>";
        let struck = "<r><rPr><strike/></rPr><t>Rp100</t></r>";
        let plain = "<r><rPr><b/></rPr><t> Rp80</t></r>";
        // A part without a font of its own has the one of the cell.
        let bare = "<r><t> Rp80</t></r>";
        let off = r#"<r><rPr><strike val="0"/><u val="none"/></rPr><t>x</t></r>"#;
        for (style, parts, expected) in [
            ("3", vec!["<t>Rp100</t>"], (true, true)),
            ("3", vec![bare], (true, true)),
            ("3", vec![both, bare], (true, true)),
            ("3", vec![both, both], (true, true)),
            ("3", vec![both, plain], (false, false)),
            ("3", vec![plain, bare], (false, false)),
            ("3", vec![both, off], (false, false)),
            ("3", vec![both, struck], (false, true)),
            // A part without text has nothing to draw a line through.
            (
                "3",
                vec![both, "<r><rPr><b/></rPr><t></t></r>"],
                (true, true),
            ),
            ("3", vec![both, "<rPh><t>x</t></rPh>"], (true, true)),
            ("0", vec![struck, struck], (false, true)),
            ("0", vec![struck, bare], (false, false)),
        ] {
            assert_eq!(lines(style, &parts.concat()), expected, "{style} {parts:?}");
        }
    }

    #[test]
    fn a_shared_text_keeps_the_lines_of_its_parts() {
        let sst = br#"<sst><si><r><rPr><strike/></rPr><t>Rp100</t></r><r><rPr/><t> Rp80</t></r></si><si><t>Rp100</t></si></sst>"#;
        let book = Book {
            strings: read_strings(sst),
            styles: vec![CellStyle {
                font: Font {
                    strike: true,
                    ..Default::default()
                },
                ..Default::default()
            }],
            locale: Locale::system(),
            from_1904: false,
        };
        let xml = br#"<worksheet><sheetData><row r="1"><c r="A1" s="0" t="s"><v>0</v></c><c r="B1" s="0" t="s"><v>1</v></c></row></sheetData></worksheet>"#;
        let sheet = book.sheet("Harga".into(), xml).unwrap();
        let cells: Vec<(&str, bool)> = sheet.rows[0]
            .cells
            .iter()
            .map(|c| (c.text.as_str(), c.strike))
            .collect();
        assert_eq!(cells, [("Rp100 Rp80", false), ("Rp100", true)]);
    }

    #[test]
    fn vertical_merge_keeps_visible_rows_below_the_last_text() {
        let sheets = book(
            r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row>
<row r="2" hidden="1"/><row r="3"/><row r="9"/></sheetData>
<mergeCells><mergeCell ref="A1:A4"/><mergeCell ref="B5:B9"/></mergeCells></worksheet>"#,
        );
        let rows = &sheets[0].rows;
        assert_eq!(rows.iter().map(|r| r.n).collect::<Vec<_>>(), [1, 3, 4]);
        assert_eq!(rows[0].cells[0].rows, 3);
        assert!(rows[1..].iter().all(|r| r.cells[0].covered));
    }

    #[test]
    fn distant_merge_ends_do_not_expand_the_whole_sheet() {
        let sheets = book(
            r#"<worksheet><sheetData><row r="1"><c r="A1"><v>1</v></c></row></sheetData>
<mergeCells><mergeCell ref="A1:A1048576"/></mergeCells></worksheet>"#,
        );
        assert!(sheets[0].truncated);
        assert_eq!(sheets[0].rows.len(), MAX_GAP as usize + 1);
    }

    #[test]
    fn merge_stops_at_the_preview_boundary() {
        let mut xml = String::from("<worksheet><sheetData>");
        for n in 1..MAX_ROWS {
            xml.push_str(&format!(r#"<row r="{n}"><c><v>1</v></c></row>"#));
        }
        let tail = format!(
            r#"</sheetData><mergeCells><mergeCell ref="A{}:A{}"/></mergeCells></worksheet>"#,
            MAX_ROWS - 1,
            MAX_ROWS + 2
        );
        let sheets = book(&format!("{xml}{tail}"));
        assert!(sheets[0].truncated);
        assert_eq!(sheets[0].rows.len(), MAX_ROWS);
        assert_eq!(sheets[0].rows[MAX_ROWS - 2].cells[0].rows, 2);

        // The discarded row's visibility is unknown, even with space left.
        xml.push_str(r#"<row hidden="1"></row><row></row>"#);
        let cut = book(&format!("{xml}{tail}"));
        assert!(cut[0].truncated);
        assert_eq!(cut[0].rows.len(), MAX_ROWS - 1);
    }

    #[test]
    fn merged_cells_cover_only_what_is_visible() {
        let sheets = book(
            r#"<worksheet><cols><col min="1" max="1" hidden="1"/></cols><sheetData><row r="1"><c r="A1" t="str"><v>Judul</v></c></row><row r="2"><c r="C2"><v>1</v></c></row></sheetData><mergeCells><mergeCell ref="A1:D1"/></mergeCells></worksheet>"#,
        );
        let top = &sheets[0].rows[0].cells;
        assert_eq!(top.len(), 3);
        assert_eq!(
            (top[0].text.as_str(), top[0].cols, top[0].rows),
            ("Judul", 3, 1)
        );
        assert!(top[1].covered && top[2].covered);
    }

    #[test]
    fn long_sheets_are_cut_and_say_so() {
        let mut xml = String::from("<worksheet><sheetData>");
        for r in 1..=MAX_ROWS + 5 {
            xml.push_str(&format!(r#"<row r="{r}"><c r="A{r}"><v>{r}</v></c></row>"#));
        }
        xml.push_str(
            r#"</sheetData><mergeCells><mergeCell ref="A1:B1"/></mergeCells></worksheet>"#,
        );
        let s = &book(&xml)[0];
        assert!(s.truncated);
        assert_eq!(s.rows.len(), MAX_ROWS);
        assert_eq!(s.rows[0].cells[0].cols, 2, "what follows the rows is kept");
    }

    #[test]
    fn column_names_and_references_match() {
        for (i, name) in [(0, "A"), (25, "Z"), (26, "AA"), (701, "ZZ"), (702, "AAA")] {
            assert_eq!(col_name(i), name);
            assert_eq!(cell_ref(&format!("{name}7")), Some((i, 7)));
        }
        assert_eq!(cell_ref("$B$12"), Some((1, 12)));
        assert_eq!(cell_ref("12"), None);
    }

    #[test]
    fn csv_samples_complete_records_with_escaped_quotes() {
        for sep in [',', ';', '\t', '|'] {
            let raw = format!("name{sep}note\r\na{sep}\"café\r\ntwo, \"\"three\"\"\"\r\nb{sep}end");
            let detected = detect_csv_delimiter(&raw);
            assert_eq!(detected, sep);
            let (rows, more) = parse_csv(&raw, detected, MAX_ROWS);
            assert!(!more);
            assert_eq!(rows.len(), 3);
            assert_eq!(rows[1], ["a", "café\r\ntwo, \"three\""]);
        }
    }

    #[test]
    fn csv_punctuation_inside_long_fields_does_not_win() {
        for raw in [
            "a,\"x;y;z\np;q;r\ns;t;u\nv;w;x\ny;z;a\"\nb,plain",
            "a,\"x;y;z\np;q;r\"\nb,\"s;t;u\nv;w;x\"",
        ] {
            let sep = detect_csv_delimiter(raw);
            assert_eq!(sep, ',');
            let (rows, more) = parse_csv(raw, sep, MAX_ROWS);
            assert!(!more);
            assert_eq!(rows.len(), 2);
            assert!(rows.iter().all(|row| row.len() == 2));
        }
    }

    #[test]
    fn csv_prefers_valid_quotes_then_width_then_separator_order() {
        assert_eq!(detect_csv_delimiter("a,b;c\nd;\"x,e\nf,g\""), ';');
        assert_eq!(detect_csv_delimiter("a,b;c;d\ne;f;\"x,y\nz,w\""), ';');
        assert_eq!(detect_csv_delimiter("a,b;c;d\nx,y;z;w"), ';');
        assert_eq!(detect_csv_delimiter("a,b;c\td|e"), ',');
        assert_eq!(detect_csv_delimiter("b;c\td|e"), ';');
        assert_eq!(detect_csv_delimiter("c\td|e"), '\t');
    }

    #[test]
    fn stray_quote_cancels_the_preference_for_quoted_fields() {
        let raw = "a|b\n1|5\" x,\"y\"";
        let sep = detect_csv_delimiter(raw);
        assert_eq!(sep, '|');
        let (rows, more) = parse_csv(raw, sep, MAX_ROWS);
        assert!(!more);
        assert_eq!(rows, [["a", "b"], ["1", "5\" x,\"y\""]]);
    }

    #[test]
    fn csv_handles_literal_and_incomplete_quotes() {
        assert_eq!(detect_csv_delimiter("5\" pipe|x\n6\" pipe|y"), '|');
        for raw in [
            "a;b,\"x\nz;y\n",
            "a;\"open",
            "a;\"one,two,three",
            "a;b;c,\"x\nz;y;w\n",
        ] {
            assert_eq!(detect_csv_delimiter(raw), ';');
        }
    }

    #[test]
    fn csv_parser_handles_quotes_delimiters_and_limits() {
        let (rows, more) = parse_csv("name,note\n\"Ali, B\",\"said \"\"hi\"\"\"\n", ',', 100);
        assert_eq!(
            rows,
            vec![vec!["name", "note"], vec!["Ali, B", "said \"hi\""]]
        );
        assert!(!more);
        assert_eq!(parse_csv("a\nb\nc", ',', 2).1, true);
        assert_eq!(parse_csv("a\nb\n\n", ',', 2).1, false);
        assert_eq!(
            parse_csv("5\" pipe,x", ',', 9).0,
            vec![vec!["5\" pipe", "x"]]
        );
        assert_eq!(detect_csv_delimiter("a;\"1,2,3\"\nb;\"4,5,6\""), ';');
        assert_eq!(detect_csv_delimiter("hanya satu"), ',');
    }
}
