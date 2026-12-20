//! DOCX to blocks for the preview window: real page sizes, the numbers Word
//! shows on lists, and the spacing, borders and fonts that styles define.

use super::docx_lists::{Numbering, State};
use super::docx_props::*;
use super::xml::Node;
use super::{image_data_url, is_safe_href, parse_rels, Rels};
use crate::archive;
use serde::Serialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;

const MAX_XML_BYTES: usize = 16 * 1024 * 1024;
const MAX_MEDIA_BYTES: usize = 40 * 1024 * 1024;
const MAX_BLOCKS: usize = 6_000;
const MAX_IMAGES: usize = 80;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DocInlineImage {
    /// Empty when the picture is in a format that cannot be shown.
    pub data_url: String,
    pub alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_pt: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocParagraph {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<&'static str>,
    pub left_pt: f32,
    pub right_pt: f32,
    pub first_pt: f32,
    pub before_pt: f32,
    pub after_pt: f32,
    /// Line spacing as a multiple of the font's own, or else in points.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_pt: Option<f32>,
    #[serde(skip_serializing_if = "no_edges")]
    pub borders: Edges,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tabs: Vec<DocTabStop>,
    /// The number or bullet in front, already counted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<DocRun>,
    /// No tab between the label and the text.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub label_close: bool,
    pub runs: Vec<DocRun>,
    /// Size of the paragraph mark, which is how tall an empty line is.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_pt: Option<f32>,
    /// Goes on after a page break, so its last line here is not a last line.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub continues: bool,
    #[serde(skip)]
    style_id: String,
    #[serde(skip)]
    contextual: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocTableCell {
    pub col_span: u16,
    pub row_span: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub valign: Option<&'static str>,
    #[serde(skip_serializing_if = "no_edges")]
    pub borders: Edges,
    pub blocks: Vec<DocBlock>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct DocTable {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<&'static str>,
    pub indent_pt: f32,
    pub cols: Vec<f32>,
    /// Cell padding: top, right, bottom, left.
    pub pad: [f32; 4],
    /// Least height per row, 0 for none.
    pub heights: Vec<f32>,
    pub rows: Vec<Vec<DocTableCell>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageSetup {
    pub width_pt: f32,
    pub height_pt: f32,
    /// Top, right, bottom, left.
    pub margins: [f32; 4],
    pub header_pt: f32,
    pub footer_pt: f32,
    #[serde(skip)]
    pub(super) continuous: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocBlock {
    Heading {
        level: u8,
        #[serde(flatten)]
        para: DocParagraph,
    },
    Paragraph(DocParagraph),
    Table(DocTable),
    Images {
        #[serde(skip_serializing_if = "Option::is_none")]
        align: Option<&'static str>,
        left_pt: f32,
        images: Vec<DocInlineImage>,
    },
    PageBreak,
    /// Ends a section: the pages before it have this size.
    Section(PageSetup),
}

impl DocBlock {
    fn para_mut(&mut self) -> Option<&mut DocParagraph> {
        match self {
            DocBlock::Heading { para, .. } | DocBlock::Paragraph(para) => Some(para),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DocxDocument {
    pub header: Vec<DocBlock>,
    pub footer: Vec<DocBlock>,
    /// The first page's own, when it has its own (possibly empty).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_header: Option<Vec<DocBlock>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_footer: Option<Vec<DocBlock>>,
    pub blocks: Vec<DocBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_font: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_family: Option<&'static str>,
    pub default_size_pt: f32,
    pub default_tab_stop_pt: f32,
    /// The file knows its pages; else they are only broken where they are full.
    pub paged: bool,
    pub truncated: bool,
}

struct Ctx<'a> {
    rels: &'a Rels,
    media: &'a HashMap<String, String>,
    styles: &'a Styles,
    nums: &'a Numbering,
    theme: &'a Theme,
    /// Footnotes (`false`) and endnotes (`true`) by id.
    notes: &'a HashMap<(bool, String), String>,
    state: &'a RefCell<State>,
    /// Older documents start tables a cell's padding to the left of the text.
    old_tables: bool,
}

/// What a table style gives the paragraphs inside, under their own style.
#[derive(Clone, Default)]
struct Base {
    para: ParaProps,
    run: RunProps,
    in_cell: bool,
}

// ---------------------------------------------------------------- paragraphs

#[derive(Default)]
struct Builder {
    runs: Vec<DocRun>,
    /// Where pages end: an index in `runs`, and whether Word recorded it itself.
    breaks: Vec<(usize, bool)>,
    before: Vec<DocInlineImage>,
    after: Vec<DocInlineImage>,
    nested: Vec<DocBlock>,
    /// Open fields: the instruction, and whether the result has begun.
    fields: Vec<(String, bool)>,
    href: Option<String>,
    vert: Option<&'static str>,
    run: RunProps,
}

impl Builder {
    fn push(&mut self, props: &RunProps, text: &str) {
        if text.is_empty() || props.hidden == Some(true) {
            return;
        }
        let mut run = props.run(text.to_string());
        run.vert = self.vert.or(run.vert);
        run.href = self.href.clone();
        if let Some((instr, true)) = self.fields.last() {
            run.field = match instr.split_whitespace().next() {
                Some("PAGE") => Some("page"),
                Some("NUMPAGES" | "SECTIONPAGES") => Some("pages"),
                Some("HYPERLINK") => {
                    let url = instr.split('"').nth(1).unwrap_or_default();
                    if run.href.is_none() && is_safe_href(url) {
                        run.href = Some(url.to_string());
                    }
                    None
                }
                _ => None,
            };
        }
        let cut = self.breaks.last().is_some_and(|b| b.0 == self.runs.len());
        match self.runs.last_mut() {
            Some(prev) if !cut && run.field.is_none() && prev.same_look(&run) => {
                prev.text.push_str(&run.text)
            }
            // A page number is one value, however many runs its old text has.
            Some(prev) if run.field.is_some() && prev.field == run.field => {}
            _ => self.runs.push(run),
        }
    }
}

fn walk_inline(parent: &Node, b: &mut Builder, ctx: &Ctx<'_>) {
    for n in &parent.kids {
        match &*n.name {
            "r" => walk_run(n, b, ctx),
            "hyperlink" => {
                let link = n.rel().and_then(|id| ctx.rels.links.get(id)).cloned();
                let outer = std::mem::replace(&mut b.href, link);
                walk_inline(n, b, ctx);
                b.href = outer;
            }
            "fldSimple" => {
                let instr = n.attr("instr").unwrap_or_default().to_string();
                b.fields.push((instr, true));
                walk_inline(n, b, ctx);
                b.fields.pop();
            }
            // Formulas, as one line of text.
            "f" => {
                let run = b.run.clone();
                for (i, part) in ["num", "den"].iter().enumerate() {
                    if i == 1 {
                        b.push(&run, "/");
                    }
                    if let Some(p) = n.kid(part) {
                        walk_inline(p, b, ctx);
                    }
                }
            }
            "sup" | "sub" => {
                let name = if &*n.name == "sup" { "super" } else { "sub" };
                let outer = b.vert.replace(name);
                walk_inline(n, b, ctx);
                b.vert = outer;
            }
            "pPr" | "rPr" | "sdtPr" | "del" | "moveFrom" => {}
            "AlternateContent" | "drawing" | "pict" | "object" | "blip" => object(n, b, ctx),
            _ => walk_inline(n, b, ctx),
        }
    }
}

fn walk_run(r: &Node, b: &mut Builder, ctx: &Ctx<'_>) {
    let rpr = r.kid("rPr");
    let mut props = b.run.clone();
    if let Some(id) = rpr.and_then(|p| p.val("rStyle")) {
        props = props.under(&ctx.styles.resolve(id).run);
    }
    props = props.under(&RunProps::read(rpr, ctx.theme));
    for n in &r.kids {
        match &*n.name {
            "t" => b.push(&props, &n.text),
            "tab" | "ptab" => b.push(&props, "\t"),
            "cr" => b.push(&props, "\n"),
            "br" => match n.attr("type") {
                Some("page") => b.breaks.push((b.runs.len(), false)),
                Some("column") => {}
                _ => b.push(&props, "\n"),
            },
            "lastRenderedPageBreak" => {
                ctx.state.borrow_mut().paged = true;
                b.breaks.push((b.runs.len(), true));
            }
            "noBreakHyphen" => b.push(&props, "\u{2011}"),
            "softHyphen" => b.push(&props, "\u{ad}"),
            "sym" => {
                let font = n.attr("font").unwrap_or_default();
                let code = n.attr("char").and_then(|c| u32::from_str_radix(c, 16).ok());
                if let Some(c) = code.and_then(char::from_u32) {
                    b.push(&props, &symbol(c, font).to_string());
                }
            }
            "fldChar" => match n.attr("fldCharType") {
                Some("begin") => b.fields.push((String::new(), false)),
                Some("separate") => {
                    if let Some(f) = b.fields.last_mut() {
                        f.1 = true;
                    }
                }
                Some("end") => {
                    // A page number that was never calculated has no text yet.
                    let empty_page = b.fields.last_mut().is_some_and(|f| {
                        !std::mem::replace(&mut f.1, true)
                            && f.0.split_whitespace().next() == Some("PAGE")
                    });
                    if empty_page {
                        b.push(&props, "1");
                    }
                    b.fields.pop();
                }
                _ => {}
            },
            "instrText" => {
                if let Some(f) = b.fields.last_mut().filter(|f| !f.1) {
                    f.0.push_str(&n.text);
                }
            }
            "footnoteReference" | "endnoteReference" => {
                let end = &*n.name == "endnoteReference";
                let id = n.attr("id").unwrap_or_default().to_string();
                if let Some(text) = ctx.notes.get(&(end, id)) {
                    let mut run = props.run(ctx.state.borrow_mut().next_note().to_string());
                    run.vert = Some("super");
                    run.note = Some(text.clone());
                    b.runs.push(run);
                }
            }
            "AlternateContent" | "drawing" | "pict" | "object" | "blip" => object(n, b, ctx),
            _ => {}
        }
    }
}

/// English Metric Units to points.
fn emu(n: Option<&Node>, attr: &str) -> Option<f32> {
    let pt = n?.num(attr)? / 12_700.0;
    (pt >= 1.0).then(|| pt.min(1600.0))
}

/// Pictures and text boxes.
fn object(n: &Node, b: &mut Builder, ctx: &Ctx<'_>) {
    let n = if &*n.name == "AlternateContent" {
        match n.kid("Choice").or_else(|| n.kid("Fallback")) {
            Some(n) => n,
            None => return,
        }
    } else {
        n
    };
    let mut boxes = Vec::new();
    n.all("txbxContent", "Fallback", &mut boxes);
    for t in &boxes {
        b.nested.extend(convert(t, ctx, &Base::default()));
    }
    let mut blips = Vec::new();
    if &*n.name == "blip" {
        blips.push(n);
    }
    n.all("blip", "txbxContent", &mut blips);
    n.all("imagedata", "txbxContent", &mut blips);
    let mut pics = Vec::new();
    n.all("pic", "txbxContent", &mut pics);
    let extent = n.find("extent");
    let alt = n.find("docPr").and_then(|d| d.attr("descr"));
    let alt: String = alt.unwrap_or_default().chars().take(300).collect();
    let image = |data_url: String, size: Option<&Node>| DocInlineImage {
        data_url,
        alt: alt.clone(),
        width_pt: emu(size, "cx"),
        height_pt: emu(size, "cy"),
    };
    let mut found = Vec::new();
    for (i, blip) in blips.iter().enumerate() {
        let Some(path) = blip.rel().and_then(|id| ctx.rels.images.get(id)) else {
            continue;
        };
        // In a group every picture has its own size.
        let own = pics
            .get(i)
            .filter(|_| blips.len() > 1)
            .and_then(|p| p.path(&["spPr", "xfrm", "ext"]));
        let url = ctx.media.get(path).cloned().unwrap_or_default();
        found.push(image(url, own.or(extent)));
    }
    let uri = n.find("graphicData").and_then(|g| g.attr("uri"));
    let drawn_by_office = uri.is_some_and(|u| u.ends_with("/chart") || u.ends_with("/diagram"));
    if drawn_by_office && found.is_empty() && boxes.is_empty() {
        found.push(image(String::new(), extent));
    }
    if b.runs.is_empty() {
        b.before.extend(found);
    } else {
        b.after.extend(found);
    }
}

fn paragraph(node: &Node, ctx: &Ctx<'_>, base: &Base, out: &mut Vec<DocBlock>) {
    let ppr = node.kid("pPr");
    let style_id = ppr
        .and_then(|p| p.val("pStyle"))
        .filter(|id| ctx.styles.has(id))
        .unwrap_or(&ctx.styles.default_para);
    let style = ctx.styles.resolve(style_id);
    let direct = ParaProps::read(ppr);
    let mut b = Builder {
        run: ctx.styles.run.under(&base.run).under(&style.run),
        ..Default::default()
    };
    walk_inline(node, &mut b, ctx);

    let low = ctx.styles.para.under(&base.para);
    let mark = RunProps::read(ppr.and_then(|p| p.kid("rPr")), ctx.theme);
    let mark = b.run.under(&mark);
    let mut label = None;
    let mut label_close = false;
    let mut props = low.under(&style.para);
    let num = direct.num.as_ref().or(style.para.num.as_ref());
    if let Some(num) = num.filter(|n| *n != "0") {
        let level = direct
            .level
            .or_else(|| ctx.nums.level_of_style(num, style_id))
            .or(style.para.level)
            .unwrap_or(0);
        let next = ctx
            .state
            .borrow_mut()
            .next_label(ctx.nums, num, level, &mark);
        if let Some((run, para, close)) = next {
            label_close = close;
            label = Some(run).filter(|r| !r.text.trim().is_empty());
            // A list set on the paragraph indents it, one in the style gives way.
            props = if direct.num.is_some() {
                props.under(&para)
            } else {
                low.under(&para).under(&style.para)
            };
        }
    }
    let props = props.under(&direct);
    let (line, line_pt) = match props.line {
        Some(Line::Times(n)) => (Some(n), None),
        Some(Line::Points(n)) => (None, Some(n)),
        None => (None, None),
    };
    let align = props.align.filter(|a| *a != "left");
    let left_pt = props.left.unwrap_or(0.0);
    let para = DocParagraph {
        align,
        left_pt,
        right_pt: props.right.unwrap_or(0.0),
        first_pt: props.first.unwrap_or(0.0),
        before_pt: props.before.unwrap_or(0.0),
        after_pt: props.after.unwrap_or(0.0),
        line,
        line_pt,
        borders: props.borders.clone().unwrap_or_default(),
        bg: props.bg.clone().filter(|c| !c.is_empty()),
        tabs: props.tab_stops(),
        label,
        label_close,
        mark_pt: mark.size_pt,
        style_id: style_id.to_string(),
        contextual: props.contextual.unwrap_or(false),
        ..Default::default()
    };

    if base.in_cell {
        let recorded = b.breaks.first() == Some(&(0, true));
        ctx.state.borrow_mut().cell_break |= recorded && out.is_empty();
        b.breaks.clear();
    } else if props.break_before == Some(true) {
        page_break(out, false);
    }
    // Breaks before any content end the page in front of this paragraph.
    let leading = b.breaks.iter().take_while(|x| x.0 == 0).count();
    let mut only_break = false;
    for (_, recorded) in b.breaks.drain(..leading) {
        page_break(out, recorded);
        only_break |= !recorded;
    }
    let images = |list: Vec<DocInlineImage>, out: &mut Vec<DocBlock>| {
        if !list.is_empty() {
            out.push(DocBlock::Images {
                align,
                left_pt,
                images: list,
            });
        }
    };
    let blank = b.runs.is_empty() && para.label.is_none() && no_edges(&para.borders);
    let has_objects = !b.before.is_empty() || !b.nested.is_empty();
    images(b.before, out);
    if !(blank && (has_objects || only_break)) {
        let mut rest = b.runs;
        let mut next = para;
        let mut done = 0;
        for (at, recorded) in b.breaks {
            if at > done {
                let tail = rest.split_off(at - done);
                let mut part = next.clone();
                part.runs = std::mem::replace(&mut rest, tail);
                part.after_pt = 0.0;
                part.continues = !rest.is_empty();
                push_para(part, props.heading, out);
                next.label = None;
                next.before_pt = 0.0;
                next.first_pt = 0.0;
                done = at;
            }
            page_break(out, recorded);
        }
        if done == 0 || !rest.is_empty() {
            next.runs = rest;
            push_para(next, props.heading, out);
        }
    }
    images(b.after, out);
    out.extend(b.nested);
    if let Some(s) = ppr.and_then(|p| p.kid("sectPr")) {
        out.push(DocBlock::Section(page_setup(s)));
    }
}

fn push_para(para: DocParagraph, heading: Option<u8>, out: &mut Vec<DocBlock>) {
    out.push(match heading.filter(|_| !para.runs.is_empty()) {
        Some(level) => DocBlock::Heading { level, para },
        None => DocBlock::Paragraph(para),
    });
}

/// Word notes where its pages ended. Right after a break that was asked for, such
/// a note is about the same break.
fn page_break(out: &mut Vec<DocBlock>, recorded: bool) {
    if !(recorded && matches!(out.last(), Some(DocBlock::PageBreak) | None)) {
        out.push(DocBlock::PageBreak);
    }
}

fn page_setup(n: &Node) -> PageSetup {
    let size = n.kid("pgSz");
    let mar = n.kid("pgMar");
    let of = |node: Option<&Node>, key: &str, default: f32, min: f32, max: f32| {
        let v = node.and_then(|n| twips(n, key)).unwrap_or(default);
        v.abs().clamp(min, max)
    };
    let width_pt = of(size, "w", 595.3, 100.0, 2400.0);
    let margin = |key: &str| of(mar, key, 72.0, 0.0, 400.0);
    let (mut left, mut right) = (margin("left"), margin("right"));
    if left + right > width_pt * 0.9 {
        (left, right) = (width_pt * 0.1, width_pt * 0.1);
    }
    PageSetup {
        width_pt,
        height_pt: of(size, "h", 841.9, 100.0, 2400.0),
        margins: [margin("top"), right, margin("bottom"), left],
        header_pt: of(mar, "header", 35.4, 0.0, 300.0),
        footer_pt: of(mar, "footer", 35.4, 0.0, 300.0),
        continuous: n.val("type") == Some("continuous"),
    }
}

fn convert(parent: &Node, ctx: &Ctx<'_>, base: &Base) -> Vec<DocBlock> {
    let mut out = Vec::new();
    convert_into(parent, ctx, base, &mut out);
    // "Don't add space between paragraphs of the same style."
    for i in 1..out.len() {
        let (a, b) = out.split_at_mut(i);
        if let (Some(a), Some(b)) = (a[i - 1].para_mut(), b[0].para_mut()) {
            if a.style_id == b.style_id {
                if a.contextual {
                    a.after_pt = 0.0;
                }
                if b.contextual {
                    b.before_pt = 0.0;
                }
            }
        }
    }
    out
}

fn convert_into(parent: &Node, ctx: &Ctx<'_>, base: &Base, out: &mut Vec<DocBlock>) {
    for n in &parent.kids {
        if ctx.state.borrow().blocks >= MAX_BLOCKS {
            return;
        }
        match &*n.name {
            "p" => {
                ctx.state.borrow_mut().blocks += 1;
                paragraph(n, ctx, base, out);
            }
            "tbl" => table(n, ctx, base, out),
            "sectPr" => out.push(DocBlock::Section(page_setup(n))),
            "sdt" | "sdtContent" | "ins" | "moveTo" | "smartTag" | "customXml" => {
                convert_into(n, ctx, base, out)
            }
            _ => {}
        }
    }
}

// -------------------------------------------------------------------- tables

struct RawCell<'a> {
    col: usize,
    span: usize,
    /// `Some(true)` starts a vertical merge, `Some(false)` goes on with one.
    merge: Option<bool>,
    node: &'a Node,
}

fn holds(row: &[RawCell<'_>], col: usize, merge: bool) -> bool {
    row.iter().any(|c| c.col == col && c.merge == Some(merge))
}

/// Rows or cells, also those inside content controls.
fn collect<'a>(parent: &'a Node, name: &str, out: &mut Vec<&'a Node>) {
    for n in &parent.kids {
        if &*n.name == name {
            out.push(n);
        } else if matches!(&*n.name, "sdt" | "sdtContent" | "ins" | "customXml") {
            collect(n, name, out);
        }
    }
}

fn count(n: Option<&Node>, child: &str) -> Option<usize> {
    n?.val(child)?.trim().parse().ok()
}

fn read_rows(node: &Node) -> (Vec<Vec<RawCell<'_>>>, Vec<f32>) {
    let mut trs = Vec::new();
    collect(node, "tr", &mut trs);
    let mut rows = Vec::new();
    let mut heights = Vec::new();
    for tr in trs {
        let trpr = tr.kid("trPr");
        let mut col = count(trpr, "gridBefore").unwrap_or(0).min(200);
        let mut tcs = Vec::new();
        collect(tr, "tc", &mut tcs);
        let mut row = Vec::new();
        for tc in tcs {
            let tcpr = tc.kid("tcPr");
            let span = count(tcpr, "gridSpan").unwrap_or(1).clamp(1, 200);
            let merge = tcpr.and_then(|p| p.kid("vMerge"));
            row.push(RawCell {
                col,
                span,
                merge: merge.map(|m| m.attr("val") == Some("restart")),
                node: tc,
            });
            col += span;
        }
        if !row.is_empty() {
            rows.push(row);
            let height = trpr.and_then(|p| twips(p.kid("trHeight")?, "val"));
            heights.push(height.unwrap_or(0.0).clamp(0.0, 1600.0));
        }
    }
    (rows, heights)
}

fn column_widths(node: &Node, rows: &[Vec<RawCell<'_>>]) -> Vec<f32> {
    let ends = rows.iter().flatten().map(|c| c.col + c.span);
    let count = ends.max().unwrap_or(1);
    let grid = node.kid("tblGrid").map(|g| &g.kids[..]).unwrap_or_default();
    let cols: Vec<f32> = grid.iter().filter_map(|c| twips(c, "w")).collect();
    if cols.len() >= count && cols.iter().all(|w| *w >= 1.0) {
        return cols;
    }
    // Without a usable grid the widths of the cells have to do, or none at all.
    let mut cols = vec![0.0f32; count];
    for c in rows.iter().flatten().filter(|c| c.span == 1) {
        let w = c.node.path(&["tcPr", "tcW"]);
        let w = w.filter(|w| w.attr("type") != Some("pct"));
        cols[c.col] = cols[c.col].max(w.and_then(|w| twips(w, "w")).unwrap_or(0.0));
    }
    if cols.iter().any(|w| *w < 1.0) {
        cols.clear();
    }
    cols
}

fn table(node: &Node, ctx: &Ctx<'_>, base: &Base, out: &mut Vec<DocBlock>) {
    let pr = node.kid("tblPr");
    let style = pr.and_then(|p| p.val("tblStyle"));
    let style = style.map(|id| ctx.styles.resolve(id)).unwrap_or_default();
    let props = style.table.under(&TableProps::read(pr));
    let look = pr.and_then(|p| p.kid("tblLook"));
    let bits = look
        .and_then(|l| u32::from_str_radix(l.attr("val")?, 16).ok())
        .unwrap_or(0x04A0);
    let flag = |name: &str, bit: u32| match look.and_then(|l| l.attr(name)) {
        Some(v) => v == "1" || v == "true",
        None => bits & bit != 0,
    };
    let has_first_row = flag("firstRow", 0x20);
    let has_bands = !flag("noHBand", 0x200);

    let (rows, heights) = read_rows(node);
    if rows.is_empty() {
        return;
    }
    let mut built: Vec<Vec<DocTableCell>> = Vec::new();
    let mut starts_page = vec![false; rows.len()];
    for (r, row) in rows.iter().enumerate() {
        let band = if has_first_row && r == 0 {
            style.first_row.as_ref()
        } else {
            let odd = (r - usize::from(has_first_row)) % 2 == 0;
            style.odd_rows.as_ref().filter(|_| has_bands && odd)
        };
        let mut cells = Vec::new();
        for (i, c) in row.iter().enumerate() {
            if c.merge == Some(false) {
                // Covered by the cell above, if one really starts there.
                let mut above = rows[..r].iter().rev();
                let start = above.find(|row| !holds(row, c.col, false));
                if start.is_some_and(|row| holds(row, c.col, true)) {
                    continue;
                }
            }
            let mut row_span = 1;
            if c.merge == Some(true) {
                let below = rows[r + 1..].iter();
                row_span += below.take_while(|row| holds(row, c.col, false)).count();
            }
            let tcpr = c.node.kid("tcPr");
            let own = read_edges(tcpr.and_then(|p| p.kid("tcBorders")));
            let edges = match band {
                Some(band) => over_edges(&props.edges, &band.edges),
                None => props.edges.clone(),
            };
            // Each side, whether it is the table's own, and the inside line else.
            let sides = [
                (r == 0, 4),
                (i + 1 == row.len(), 5),
                (r + row_span == rows.len(), 4),
                (i == 0, 5),
            ];
            let borders = std::array::from_fn(|s| {
                let (outer, inner) = sides[s];
                let from_table = &edges[if outer { s } else { inner }];
                let edge = own[s].as_ref().or(from_table.as_ref());
                edge.cloned().unwrap_or_default()
            });
            let mut inside = Base {
                para: style.para.clone(),
                run: style.run.clone(),
                in_cell: true,
            };
            if let Some(band) = band {
                inside.para = inside.para.under(&band.para);
                inside.run = inside.run.under(&band.run);
            }
            let outer_flag = std::mem::take(&mut ctx.state.borrow_mut().cell_break);
            let blocks = convert(c.node, ctx, &inside);
            let flag = std::mem::replace(&mut ctx.state.borrow_mut().cell_break, outer_flag);
            starts_page[r] |= flag;
            cells.push(DocTableCell {
                col_span: c.span as u16,
                row_span: row_span as u16,
                bg: shade(tcpr)
                    .or_else(|| band.and_then(|b| b.bg.clone()))
                    .filter(|c| !c.is_empty()),
                valign: match tcpr.and_then(|p| p.val("vAlign")) {
                    Some("center") => Some("middle"),
                    Some("bottom") => Some("bottom"),
                    _ => None,
                },
                borders,
                blocks,
            });
        }
        built.push(cells);
    }

    let pad = [0.0, 5.4, 0.0, 5.4];
    let whole = DocTable {
        align: props.align,
        indent_pt: props.indent.unwrap_or(0.0)
            - if ctx.old_tables && props.align.is_none() {
                props.pad[3].unwrap_or(pad[3])
            } else {
                0.0
            },
        cols: column_widths(node, &rows),
        pad: std::array::from_fn(|i| props.pad[i].unwrap_or(pad[i])),
        ..Default::default()
    };
    // Word's own page ends split the table, unless a merged cell crosses them.
    let mut part = whole.clone();
    let mut open_until = 0;
    for (r, (row, height)) in built.into_iter().zip(heights).enumerate() {
        if starts_page[r] && r >= open_until && !base.in_cell {
            if !part.rows.is_empty() {
                out.push(DocBlock::Table(std::mem::replace(&mut part, whole.clone())));
            }
            page_break(out, true);
        }
        let tallest = row.iter().map(|c| c.row_span as usize).max();
        open_until = open_until.max(r + tallest.unwrap_or(1));
        part.rows.push(row);
        part.heights.push(height);
    }
    out.push(DocBlock::Table(part));
}

// ------------------------------------------------------------------ document

fn read_notes(path: &Path, file: &str, end: bool, out: &mut HashMap<(bool, String), String>) {
    let bytes = archive::read_entry_bytes(path, file, 4 * 1024 * 1024);
    let Ok(root) = bytes.and_then(|b| Node::parse(&b)) else {
        return;
    };
    for n in root.kids.iter().flat_map(|r| &r.kids) {
        let Some(id) = n.attr("id") else { continue };
        let mut paras = Vec::new();
        n.all("p", "Fallback", &mut paras);
        let lines = paras.iter().map(|p| {
            let mut parts = Vec::new();
            p.all("t", "del", &mut parts);
            parts.iter().map(|t| t.text.as_str()).collect::<String>()
        });
        let text = lines.collect::<Vec<_>>().join("\n").trim().to_string();
        if !text.is_empty() {
            out.insert((end, id.to_string()), text);
        }
    }
}

/// The first header (`true`) and footer, for all pages and for page one (`true`),
/// and whether page one is different at all.
fn references(body: &Node) -> (HashMap<(bool, bool), String>, bool) {
    let mut sections = Vec::new();
    body.all("sectPr", "txbxContent", &mut sections);
    let mut out = HashMap::new();
    for n in sections.iter().flat_map(|s| &s.kids) {
        let header = &*n.name == "headerReference";
        if !header && &*n.name != "footerReference" || n.attr("type") == Some("even") {
            continue;
        }
        if let Some(id) = n.rel() {
            let first = n.attr("type") == Some("first");
            out.entry((header, first)).or_insert_with(|| id.to_string());
        }
    }
    let own_first = sections.first().and_then(|s| s.on("titlePg"));
    (out, own_first.unwrap_or(false))
}

pub fn parse_docx(path: &Path) -> Result<DocxDocument, String> {
    let read = |name: &str, max: usize| archive::read_entry_bytes(path, name, max).ok();
    let xml = archive::read_entry_bytes(path, "word/document.xml", MAX_XML_BYTES)?;
    let root = Node::parse(&xml)?;
    drop(xml);
    let body = root
        .path(&["document", "body"])
        .ok_or("missing document body")?;
    let rels = read("word/_rels/document.xml.rels", 1024 * 1024)
        .map(|b| parse_rels(&b, "word"))
        .unwrap_or_default();
    let theme = read("word/theme/theme1.xml", 1024 * 1024)
        .map(|b| Theme::read(&b))
        .unwrap_or_default();
    let styles = read("word/styles.xml", 4 * 1024 * 1024)
        .map(|b| Styles::read(&b, &theme))
        .unwrap_or_default();
    let nums = read("word/numbering.xml", 4 * 1024 * 1024)
        .map(|b| Numbering::read(&b, &theme))
        .unwrap_or_default();
    let settings = read("word/settings.xml", 1024 * 1024).and_then(|b| Node::parse(&b).ok());
    let settings = settings.unwrap_or_default();
    let tab_stop = settings
        .find("defaultTabStop")
        .and_then(|n| twips(n, "val"));
    let mut compat = Vec::new();
    settings.all("compatSetting", "", &mut compat);
    let mode = compat
        .iter()
        .find(|n| n.attr("name") == Some("compatibilityMode"));
    let mode = mode.and_then(|n| n.num("val"));
    let mut notes = HashMap::new();
    read_notes(path, "word/footnotes.xml", false, &mut notes);
    read_notes(path, "word/endnotes.xml", true, &mut notes);

    let (refs, own_first) = references(body);
    let part = |header: bool, first: bool| -> Option<(Node, Rels)> {
        let target = rels.targets.get(refs.get(&(header, first))?)?;
        let node = Node::parse(&read(target, 4 * 1024 * 1024)?).ok()?;
        let (dir, file) = target.rsplit_once('/').unwrap_or(("", target));
        let own = read(&format!("{dir}/_rels/{file}.rels"), 512 * 1024)
            .map(|b| parse_rels(&b, dir))
            .unwrap_or_default();
        Some((node, own))
    };
    let parts = [(true, false), (false, false), (true, true), (false, true)]
        .map(|(header, first)| part(header, first));

    let mut wanted: HashSet<&str> = HashSet::new();
    let part_rels = parts.iter().flatten().map(|(_, r)| r);
    for image in part_rels.chain([&rels]).flat_map(|r| r.images.values()) {
        if wanted.len() < MAX_IMAGES {
            wanted.insert(image);
        }
    }
    let media: HashMap<String, String> = if wanted.is_empty() {
        HashMap::new()
    } else {
        archive::read_entries_matching(path, |n| wanted.contains(n), MAX_MEDIA_BYTES)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(k, v)| image_data_url(&k, &v).map(|u| (k, u)))
            .collect()
    };

    let state = RefCell::new(State::default());
    let run = |node: &Node, rels: &Rels| {
        let ctx = Ctx {
            rels,
            media: &media,
            styles: &styles,
            nums: &nums,
            theme: &theme,
            notes: &notes,
            state: &state,
            old_tables: mode.is_some_and(|m| m < 15.0),
        };
        convert(node, &ctx, &Base::default())
    };
    let [header, footer, first_header, first_footer] = parts.map(|p| {
        let blocks = p.map(|(node, rels)| node.kids.iter().flat_map(|k| run(k, &rels)).collect());
        blocks.unwrap_or_default()
    });
    state.replace(State::default());
    let mut blocks = run(body, &rels);
    let truncated = state.borrow().blocks >= MAX_BLOCKS;
    let paged = state.borrow().paged;

    // A section says how it begins itself, so the break belongs to the one before.
    let mut begins_new_page = false;
    for i in (0..blocks.len()).rev() {
        if let DocBlock::Section(s) = &blocks[i] {
            let continuous = s.continuous;
            let broken = matches!(blocks.get(i + 1), Some(DocBlock::PageBreak));
            if begins_new_page && !broken {
                blocks.insert(i + 1, DocBlock::PageBreak);
            }
            begins_new_page = !continuous;
        }
    }

    let normal = styles.resolve(&styles.default_para).run;
    let normal = styles.run.under(&normal);
    Ok(DocxDocument {
        header,
        footer,
        first_header: own_first.then_some(first_header),
        first_footer: own_first.then_some(first_footer),
        blocks,
        default_family: normal.font.as_deref().map(font_family),
        default_font: normal.font,
        default_size_pt: normal.size_pt.unwrap_or(10.0),
        default_tab_stop_pt: tab_stop.unwrap_or(36.0).clamp(6.0, 300.0),
        paged,
        truncated,
    })
}

#[cfg(test)]
#[path = "docx_tests.rs"]
mod tests;
