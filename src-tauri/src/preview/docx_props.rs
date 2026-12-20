//! Formatting in a DOCX: run, paragraph and table properties, and the styles
//! they are layered from.

use super::xml::Node;
use serde::Serialize;
use std::collections::HashMap;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocRun {
    pub text: String,
    #[serde(skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub italic: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub underline: bool,
    #[serde(skip_serializing_if = "is_false")]
    pub strike: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub href: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub highlight: Option<String>,
    /// The font's own name; `font_family` is what stands in when it is missing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub font_family: Option<&'static str>,
    /// `super` or `sub`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vert: Option<&'static str>,
    /// `all` or `small`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caps: Option<&'static str>,
    /// `page` or `pages`: the text is whatever the page it lands on says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub field: Option<&'static str>,
    /// The footnote this reference opens.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl DocRun {
    /// Whether the text of `o` can simply go on in this run.
    pub fn same_look(&self, o: &DocRun) -> bool {
        self.field.is_none()
            && self.note.is_none()
            && (self.bold, self.italic, self.underline, self.strike)
                == (o.bold, o.italic, o.underline, o.strike)
            && (&self.href, self.size_pt, &self.color) == (&o.href, o.size_pt, &o.color)
            && (&self.highlight, &self.font) == (&o.highlight, &o.font)
            && (self.vert, self.caps) == (o.vert, o.caps)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocTabStop {
    pub pos_pt: f32,
    pub align: &'static str,
    /// Dots or a line up to the stop, as in a table of contents.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leader: Option<&'static str>,
}

/// Top, right, bottom and left, each a CSS border or empty.
pub type Edges = [String; 4];

pub fn no_edges(e: &Edges) -> bool {
    e.iter().all(String::is_empty)
}

pub fn hex_color(raw: &str) -> Option<String> {
    let s = raw.trim().trim_start_matches('#');
    (s.len() == 6 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| format!("#{}", s.to_ascii_uppercase()))
}

/// A font name that is safe to put in a style.
pub fn font_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let ok = !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'));
    ok.then(|| name.to_string())
}

pub fn font_family(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| lower.contains(w));
    let serif = [
        "times",
        "georgia",
        "cambria",
        "garamond",
        "antiqua",
        "palatino",
        "century",
        "serif",
        "bookman",
        "roman",
        "constantia",
        "baskerville",
        "amiri",
        "arabic typesetting",
    ];
    if has(&["mono", "consol", "courier", "fira code", "typewriter"]) {
        "mono"
    } else if !lower.contains("sans") && has(&serif) {
        "serif"
    } else {
        "sans"
    }
}

/// The document theme's heading and body fonts.
#[derive(Default)]
pub struct Theme {
    major: Option<String>,
    minor: Option<String>,
}

impl Theme {
    pub fn read(xml: &[u8]) -> Self {
        let Ok(root) = Node::parse(xml) else {
            return Self::default();
        };
        let face = |which: &str| font_name(root.find(which)?.kid("latin")?.attr("typeface")?);
        Theme {
            major: face("majorFont"),
            minor: face("minorFont"),
        }
    }

    fn font(&self, fonts: &Node) -> Option<String> {
        for key in ["asciiTheme", "hAnsiTheme"] {
            let themed = match fonts.attr(key) {
                Some(which) if which.starts_with("major") => &self.major,
                Some(_) => &self.minor,
                None => continue,
            };
            if themed.is_some() {
                return themed.clone();
            }
        }
        ["ascii", "hAnsi"]
            .iter()
            .find_map(|k| font_name(fonts.attr(k)?))
    }
}

/// Every field from the upper layer, or the lower one where it says nothing.
macro_rules! layered {
    ($low:expr, $top:expr; $($f:ident),+ $(,)?; $($rest:tt)*) => {
        Self { $($f: $top.$f.clone().or_else(|| $low.$f.clone()),)+ $($rest)* }
    };
}

#[derive(Debug, Clone, Default)]
pub struct RunProps {
    pub bold: Option<bool>,
    italic: Option<bool>,
    pub underline: Option<bool>,
    strike: Option<bool>,
    pub hidden: Option<bool>,
    caps: Option<&'static str>,
    vert: Option<&'static str>,
    pub size_pt: Option<f32>,
    /// Empty: explicitly the automatic colour.
    color: Option<String>,
    highlight: Option<String>,
    pub font: Option<String>,
}

fn highlight_color(name: &str) -> &'static str {
    match name {
        "yellow" => "#FFFF00",
        "green" => "#00FF00",
        "cyan" => "#00FFFF",
        "magenta" => "#FF00FF",
        "blue" => "#0000FF",
        "red" => "#FF0000",
        "darkBlue" => "#000080",
        "darkCyan" => "#008080",
        "darkGreen" => "#008000",
        "darkMagenta" => "#800080",
        "darkRed" => "#800000",
        "darkYellow" => "#808000",
        "darkGray" => "#808080",
        "lightGray" => "#C0C0C0",
        "black" => "#000000",
        _ => "",
    }
}

/// The fill of a shading element; empty when it says "none".
pub fn shade(n: Option<&Node>) -> Option<String> {
    Some(hex_color(n?.kid("shd")?.attr("fill")?).unwrap_or_default())
}

impl RunProps {
    pub fn read(rpr: Option<&Node>, theme: &Theme) -> Self {
        let Some(n) = rpr else {
            return Self::default();
        };
        let caps =
            |child: &str, name: &'static str| n.on(child).map(|on| if on { name } else { "" });
        Self {
            bold: n.on("b"),
            italic: n.on("i"),
            underline: n.on("u"),
            strike: n.on("strike").or_else(|| n.on("dstrike")),
            hidden: n.on("vanish"),
            caps: caps("caps", "all").or_else(|| caps("smallCaps", "small")),
            vert: n.val("vertAlign").map(|v| match v {
                "superscript" => "super",
                "subscript" => "sub",
                _ => "",
            }),
            size_pt: n
                .kid("sz")
                .and_then(|s| s.num("val"))
                .map(|half| (half / 2.0).clamp(1.0, 200.0)),
            color: n.val("color").map(|c| hex_color(c).unwrap_or_default()),
            highlight: n
                .val("highlight")
                .map(|h| highlight_color(h).to_string())
                .or_else(|| shade(rpr)),
            font: n.kid("rFonts").and_then(|f| theme.font(f)),
        }
    }

    /// These with `top` laid over them.
    pub fn under(&self, top: &Self) -> Self {
        layered!(self, top; bold, italic, underline, strike, hidden, caps, vert,
            size_pt, color, highlight, font;)
    }

    pub fn run(&self, text: String) -> DocRun {
        let on = |v: Option<bool>| v.unwrap_or(false);
        let some = |v: &Option<String>| v.clone().filter(|s| !s.is_empty());
        DocRun {
            text,
            bold: on(self.bold),
            italic: on(self.italic),
            underline: on(self.underline),
            strike: on(self.strike),
            size_pt: self.size_pt,
            color: some(&self.color),
            highlight: some(&self.highlight),
            font_family: self.font.as_deref().map(font_family),
            font: self.font.clone(),
            vert: self.vert.filter(|v| !v.is_empty()),
            caps: self.caps.filter(|v| !v.is_empty()),
            ..Default::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    Times(f32),
    Points(f32),
}

#[derive(Debug, Clone, Default)]
pub struct ParaProps {
    pub heading: Option<u8>,
    pub align: Option<&'static str>,
    pub left: Option<f32>,
    pub right: Option<f32>,
    pub first: Option<f32>,
    pub before: Option<f32>,
    pub after: Option<f32>,
    pub line: Option<Line>,
    pub borders: Option<Edges>,
    pub bg: Option<String>,
    pub contextual: Option<bool>,
    pub break_before: Option<bool>,
    pub num: Option<String>,
    pub level: Option<u8>,
    /// Additive over the layers; without an alignment it clears a stop.
    tabs: Vec<(f32, Option<&'static str>, Option<&'static str>)>,
}

/// Twentieths of a point, the unit of most lengths.
pub fn twips(n: &Node, attr: &str) -> Option<f32> {
    Some(n.num(attr)? / 20.0)
}

fn border_css(n: &Node) -> String {
    let kind = n.attr("val").unwrap_or("single").to_ascii_lowercase();
    if matches!(kind.as_str(), "nil" | "none") {
        return String::new();
    }
    let double = ["double", "triple", "thinthick", "thickthin"]
        .iter()
        .any(|w| kind.contains(w));
    let style = if double {
        "double"
    } else if kind.contains("dash") {
        "dashed"
    } else if kind.contains("dot") {
        "dotted"
    } else {
        "solid"
    };
    // In eighths of a point. CSS counts both lines and the gap, Word one line.
    let width = n.num("sz").unwrap_or(4.0) / 8.0;
    let width = if double {
        (width * 3.0).clamp(2.25, 6.0)
    } else {
        width.clamp(0.5, 6.0)
    };
    let color = n.attr("color").and_then(hex_color);
    let color = color.as_deref().unwrap_or("#000000");
    format!("{width}pt {style} {color}")
}

pub fn align_name(v: &str) -> Option<&'static str> {
    match v {
        "center" => Some("center"),
        "right" | "end" => Some("right"),
        "both" | "distribute" => Some("justify"),
        "left" | "start" => Some("left"),
        _ => None,
    }
}

fn side<'a>(n: &'a Node, a: &str, b: &str) -> Option<&'a Node> {
    n.kid(a).or_else(|| n.kid(b))
}

impl ParaProps {
    pub fn read(ppr: Option<&Node>) -> Self {
        let Some(n) = ppr else {
            return Self::default();
        };
        let outline = n.val("outlineLvl").and_then(|v| v.parse::<u8>().ok());
        let mut p = Self {
            heading: outline.filter(|l| *l < 6).map(|l| l + 1),
            align: n.val("jc").and_then(align_name),
            bg: shade(ppr),
            contextual: n.on("contextualSpacing"),
            break_before: n.on("pageBreakBefore"),
            ..Default::default()
        };
        if let Some(ind) = n.kid("ind") {
            let left = twips(ind, "left").or_else(|| twips(ind, "start"));
            let right = twips(ind, "right").or_else(|| twips(ind, "end"));
            p.left = left.map(|v| v.clamp(-72.0, 600.0));
            p.right = right.map(|v| v.clamp(-72.0, 600.0));
            p.first = twips(ind, "hanging")
                .map(|v| -v)
                .or_else(|| twips(ind, "firstLine"))
                .map(|v| v.clamp(-300.0, 300.0));
        }
        if let Some(s) = n.kid("spacing") {
            let gap = |key: &str, auto_key: &str| {
                if matches!(s.attr(auto_key), Some("1" | "true" | "on")) {
                    return Some(14.0);
                }
                twips(s, key).map(|v| v.clamp(0.0, 400.0))
            };
            p.before = gap("before", "beforeAutospacing");
            p.after = gap("after", "afterAutospacing");
            p.line = s.num("line").map(|v| match s.attr("lineRule") {
                Some("exact" | "atLeast") => Line::Points((v / 20.0).clamp(1.0, 400.0)),
                _ => Line::Times((v / 240.0).clamp(0.5, 6.0)),
            });
        }
        if let Some(b) = n.kid("pBdr") {
            let css = |k: Option<&Node>| k.map(border_css).unwrap_or_default();
            p.borders = Some([
                css(b.kid("top")),
                css(side(b, "right", "end")),
                css(b.kid("bottom")),
                css(side(b, "left", "start")),
            ]);
        }
        if let Some(num) = n.kid("numPr") {
            p.num = num.val("numId").map(str::to_string);
            let level = num.val("ilvl").and_then(|v| v.parse::<u8>().ok());
            p.level = level.map(|l| l.min(8));
        }
        for t in n.kid("tabs").map(|t| &t.kids[..]).unwrap_or_default() {
            let Some(pos) = twips(t, "pos") else { continue };
            let align = match t.attr("val").unwrap_or("left") {
                "bar" => continue,
                "clear" => None,
                "center" => Some("center"),
                "right" | "end" | "decimal" => Some("right"),
                _ => Some("left"),
            };
            let leader = match t.attr("leader") {
                Some("dot" | "middleDot") => Some("dotted"),
                Some("hyphen") => Some("dashed"),
                Some("underscore" | "heavy") => Some("solid"),
                _ => None,
            };
            p.tabs.push((pos, align, leader));
        }
        p
    }

    pub fn under(&self, top: &Self) -> Self {
        layered!(self, top; heading, align, left, right, first, before, after, line,
            borders, bg, contextual, break_before, num, level;
            tabs: self.tabs.iter().chain(&top.tabs).copied().collect(),)
    }

    pub fn tab_stops(&self) -> Vec<DocTabStop> {
        let mut out: Vec<DocTabStop> = Vec::new();
        for (pos_pt, align, leader) in self.tabs.iter().copied() {
            out.retain(|t| (t.pos_pt - pos_pt).abs() >= 1.0);
            if let Some(align) = align {
                out.push(DocTabStop {
                    pos_pt,
                    align,
                    leader,
                });
            }
        }
        out.sort_by(|a, b| a.pos_pt.total_cmp(&b.pos_pt));
        out
    }
}

/// Table borders: top, right, bottom, left, inside horizontal, inside vertical.
/// `None` says nothing, an empty string says "no line".
pub type TableEdges = [Option<String>; 6];

pub fn read_edges(n: Option<&Node>) -> TableEdges {
    let Some(n) = n else {
        return Default::default();
    };
    [
        n.kid("top"),
        side(n, "right", "end"),
        n.kid("bottom"),
        side(n, "left", "start"),
        n.kid("insideH"),
        n.kid("insideV"),
    ]
    .map(|e| e.map(border_css))
}

pub fn over_edges(low: &TableEdges, top: &TableEdges) -> TableEdges {
    std::array::from_fn(|i| top[i].clone().or_else(|| low[i].clone()))
}

#[derive(Debug, Clone, Default)]
pub struct TableProps {
    pub edges: TableEdges,
    pub pad: [Option<f32>; 4],
    pub align: Option<&'static str>,
    pub indent: Option<f32>,
}

impl TableProps {
    pub fn read(pr: Option<&Node>) -> Self {
        let Some(n) = pr else {
            return Self::default();
        };
        let mar = n.kid("tblCellMar");
        let pad = |a: &str, b: &str| Some(twips(side(mar?, a, b)?, "w")?.clamp(0.0, 72.0));
        let indent = n.kid("tblInd").filter(|i| i.attr("type") != Some("pct"));
        Self {
            edges: read_edges(n.kid("tblBorders")),
            pad: [
                pad("top", "top"),
                pad("right", "end"),
                pad("bottom", "bottom"),
                pad("left", "start"),
            ],
            align: n
                .val("jc")
                .and_then(align_name)
                .filter(|a| matches!(*a, "center" | "right")),
            indent: indent
                .and_then(|i| twips(i, "w"))
                .map(|v| v.clamp(-100.0, 600.0)),
        }
    }

    pub fn under(&self, top: &Self) -> Self {
        Self {
            edges: over_edges(&self.edges, &top.edges),
            pad: std::array::from_fn(|i| top.pad[i].or(self.pad[i])),
            align: top.align.or(self.align),
            indent: top.indent.or(self.indent),
        }
    }
}

/// What a table style does to its first row or to every other row.
#[derive(Debug, Clone, Default)]
pub struct Band {
    pub para: ParaProps,
    pub run: RunProps,
    pub bg: Option<String>,
    pub edges: TableEdges,
}

#[derive(Debug, Clone, Default)]
pub struct Style {
    based_on: Option<String>,
    pub para: ParaProps,
    pub run: RunProps,
    pub table: TableProps,
    pub first_row: Option<Band>,
    pub odd_rows: Option<Band>,
}

#[derive(Default)]
pub struct Styles {
    map: HashMap<String, Style>,
    pub default_para: String,
    /// The document's defaults, under every style.
    pub para: ParaProps,
    pub run: RunProps,
}

fn heading_from_name(name: &str) -> Option<u8> {
    let lower = name.to_lowercase();
    match lower.as_str() {
        "title" => return Some(1),
        "subtitle" => return Some(2),
        _ => {}
    }
    let level = ["heading", "ttulo", "título", "titulo", "judul"]
        .iter()
        .find_map(|p| lower.strip_prefix(p)?.trim().parse::<u8>().ok())?;
    (level > 0).then(|| level.min(6))
}

impl Styles {
    pub fn read(xml: &[u8], theme: &Theme) -> Self {
        let mut out = Self::default();
        let Ok(root) = Node::parse(xml) else {
            return out;
        };
        let Some(root) = root.kid("styles") else {
            return out;
        };
        if let Some(d) = root.kid("docDefaults") {
            out.para = ParaProps::read(d.path(&["pPrDefault", "pPr"]));
            out.run = RunProps::read(d.path(&["rPrDefault", "rPr"]), theme);
        }
        for n in root.kids.iter().filter(|k| &*k.name == "style") {
            let Some(id) = n.attr("styleId") else {
                continue;
            };
            let mut s = Style {
                based_on: n.val("basedOn").map(str::to_string),
                para: ParaProps::read(n.kid("pPr")),
                run: RunProps::read(n.kid("rPr"), theme),
                table: TableProps::read(n.kid("tblPr")),
                ..Default::default()
            };
            if n.attr("type").unwrap_or("paragraph") == "paragraph" {
                let named = || heading_from_name(id).or_else(|| heading_from_name(n.val("name")?));
                s.para.heading = s.para.heading.or_else(named);
                if matches!(n.attr("default"), Some("1" | "true" | "on")) {
                    out.default_para = id.to_string();
                }
            }
            for c in n.kids.iter().filter(|k| &*k.name == "tblStylePr") {
                let band = Some(Band {
                    para: ParaProps::read(c.kid("pPr")),
                    run: RunProps::read(c.kid("rPr"), theme),
                    bg: shade(c.kid("tcPr")),
                    edges: read_edges(c.path(&["tcPr", "tcBorders"])),
                });
                match c.attr("type") {
                    Some("firstRow") => s.first_row = band,
                    Some("band1Horz") => s.odd_rows = band,
                    _ => {}
                }
            }
            out.map.insert(id.to_string(), s);
        }
        out
    }

    pub fn has(&self, id: &str) -> bool {
        self.map.contains_key(id)
    }

    /// A style with everything it is based on.
    pub fn resolve(&self, id: &str) -> Style {
        let mut chain = Vec::new();
        let mut cur = Some(id);
        while let Some(s) = cur.and_then(|id| self.map.get(id)) {
            if chain.len() >= 12 {
                break;
            }
            chain.push(s);
            cur = s.based_on.as_deref();
        }
        let mut out = Style::default();
        for s in chain.into_iter().rev() {
            out = Style {
                based_on: None,
                para: out.para.under(&s.para),
                run: out.run.under(&s.run),
                table: out.table.under(&s.table),
                first_row: s.first_row.clone().or(out.first_row),
                odd_rows: s.odd_rows.clone().or(out.odd_rows),
            };
        }
        out
    }
}

/// Symbol fonts put their pictures where letters are; these are the common ones.
pub fn symbol(c: char, font: &str) -> char {
    let lower = font.to_ascii_lowercase();
    let code = match c as u32 {
        code @ 0xF000..=0xF0FF => code - 0xF000,
        code if code <= 0xFF && is_symbol_font(&lower) => code,
        _ => return c,
    };
    if lower.contains("wingdings 2") {
        return match code {
            0x50 => '✓',
            0x4F => '✗',
            0x52 => '☑',
            0x53 | 0x54 => '☒',
            0xA3 | 0x2A => '☐',
            _ => '•',
        };
    }
    if lower.contains("wingdings") {
        return match code {
            0xFC => '✓',
            0xFB => '✗',
            0xFE => '☑',
            0xFD => '☒',
            0x6F | 0x71 | 0x72 | 0xA8 => '☐',
            0x6E | 0xA7 => '▪',
            0xD8 => '➢',
            0x76 => '❖',
            0xE0 => '→',
            0xDF => '←',
            0xE8 => '➔',
            0x4A => '☺',
            0x4C => '☹',
            0x28 => '☎',
            0x2A => '✉',
            0xAB => '★',
            _ => '•',
        };
    }
    match code {
        0xA8 => '♦',
        0xAE => '→',
        0xA3 => '≤',
        0xB3 => '≥',
        0xB4 => '×',
        0xB1 => '±',
        0xB0 => '°',
        0xB9 => '≠',
        0xA5 => '∞',
        0xD6 => '√',
        0x61 => 'α',
        0x62 => 'β',
        0x67 => 'γ',
        0x64 => 'δ',
        0x6C => 'λ',
        0x6D => 'μ',
        0x70 => 'π',
        0x73 => 'σ',
        0x53 => 'Σ',
        0x44 => 'Δ',
        0x57 => 'Ω',
        _ => '•',
    }
}

pub fn is_symbol_font(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    ["symbol", "wingdings", "webdings"]
        .iter()
        .any(|w| lower.contains(w))
}
