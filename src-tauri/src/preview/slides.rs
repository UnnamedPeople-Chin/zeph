//! PPTX to slides for the preview window: shapes where they are on the slide,
//! with what they inherit from the layout, the master and the theme.

use super::colors::Palette;
use super::docx_lists::number_text;
use super::docx_props::{font_family, font_name, DocRun};
use super::xml::Node;
use super::{image_data_url, parse_rels, Rels};
use crate::archive;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::rc::Rc;

const MAX_SLIDES: usize = 100;
const MAX_SHAPES: usize = 400;
const MAX_PART_BYTES: usize = 16 * 1024 * 1024;
const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlidePara {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub align: Option<&'static str>,
    pub left_pt: f32,
    pub first_pt: f32,
    pub before_pt: f32,
    pub after_pt: f32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_pt: Option<f32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<DocRun>,
    pub runs: Vec<DocRun>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark_pt: Option<f32>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlideText {
    pub paras: Vec<SlidePara>,
    /// `top`, `middle` or `bottom`.
    pub anchor: &'static str,
    /// Top, right, bottom, left.
    pub inset: [f32; 4],
    #[serde(skip_serializing_if = "is_false")]
    pub no_wrap: bool,
    /// Text turned by this many degrees inside its box.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turned: Option<i16>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlideCell {
    pub text: SlideText,
    pub cols: usize,
    pub rows: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Top, right, bottom, left.
    pub borders: [String; 4],
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlideTable {
    pub cols: Vec<f32>,
    pub heights: Vec<f32>,
    pub rows: Vec<Vec<SlideCell>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlideShape {
    /// Left, top, width and height in points.
    pub at: [f32; 4],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub turn: Option<f32>,
    /// Mirrored sideways, upside down.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub flip: Option<[bool; 2]>,
    /// The name of a preset shape; `path` for a drawn one.
    pub geom: String,
    /// Corner radius as a part of the shorter side.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub round: Option<f32>,
    /// Width and height of the drawing's own space, and the drawing as SVG data.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<(f32, f32, String)>,
    /// A CSS background.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fill: Option<String>,
    /// Width, style and colour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<(f32, &'static str, String)>,
    /// Which of the presentation's images, or -1 for one that cannot be shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub image: Option<i32>,
    /// Parts of the image cut away: top, right, bottom, left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crop: Option<[f32; 4]>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<SlideText>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub table: Option<SlideTable>,
    /// `chart` or `diagram`: something only the real program draws.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub missing: Option<&'static str>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SlideData {
    pub number: usize,
    pub title: String,
    #[serde(skip_serializing_if = "is_false")]
    pub hidden: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_image: Option<i32>,
    pub shapes: Vec<SlideShape>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Deck {
    pub width_pt: f32,
    pub height_pt: f32,
    pub images: Vec<String>,
    pub slides: Vec<SlideData>,
    pub truncated: bool,
}

// --------------------------------------------------------------- text styles

#[derive(Debug, Clone)]
enum Bullet {
    None,
    Char(String, String),
    Auto(String, u32),
}

/// One level of a text style; what is missing comes from the layer below.
#[derive(Debug, Clone, Default)]
struct Level {
    align: Option<&'static str>,
    left: Option<f32>,
    first: Option<f32>,
    /// Points, or a part of the font size when negative.
    before: Option<f32>,
    after: Option<f32>,
    line: Option<f32>,
    bullet: Option<Bullet>,
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    vert: Option<f32>,
    caps: Option<bool>,
    size: Option<f32>,
    color: Option<String>,
    font: Option<String>,
}

/// English Metric Units.
fn emu(n: &Node, attr: &str) -> Option<f32> {
    Some(n.num(attr)? / 12_700.0)
}

fn spacing(n: Option<&Node>) -> Option<f32> {
    let n = n?;
    if let Some(p) = n.kid("spcPct") {
        return Some(-p.num("val")? / 100_000.0);
    }
    Some(n.kid("spcPts")?.num("val")? / 100.0)
}

impl Level {
    fn run(n: Option<&Node>, theme: &Palette) -> Self {
        let Some(n) = n else {
            return Self::default();
        };
        let flag = |key: &str| n.attr(key).map(|v| v == "1" || v == "true");
        let face = n.kid("latin").and_then(|l| l.attr("typeface"));
        Self {
            bold: flag("b"),
            italic: flag("i"),
            underline: n.attr("u").map(|v| v != "none"),
            strike: n.attr("strike").map(|v| v != "noStrike"),
            vert: n.num("baseline"),
            caps: n.attr("cap").map(|v| v != "none"),
            size: n.num("sz").map(|v| (v / 100.0).clamp(1.0, 400.0)),
            color: n.kid("solidFill").and_then(|f| theme.color(f)).or_else(|| {
                // Text with a gradient gets its first colour.
                theme.color(n.path(&["gradFill", "gsLst"])?.kids.first()?)
            }),
            font: match face {
                Some(f) if f.starts_with("+mj") => theme.major.clone(),
                Some(f) if f.starts_with("+mn") => theme.minor.clone(),
                Some(f) => font_name(f),
                None => None,
            },
            ..Default::default()
        }
    }

    fn para(n: Option<&Node>, theme: &Palette) -> Self {
        let Some(n) = n else {
            return Self::default();
        };
        let auto = |b: &Node| {
            let start = b
                .attr("startAt")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(1)
                .max(1);
            Bullet::Auto(b.attr("type").unwrap_or_default().into(), start)
        };
        let sign = |b: &Node| {
            let font = n.kid("buFont").and_then(|f| f.attr("typeface"));
            let sign = b.attr("char").unwrap_or("•");
            Bullet::Char(sign.into(), font.unwrap_or_default().into())
        };
        Self {
            align: match n.attr("algn") {
                Some("ctr") => Some("center"),
                Some("r") => Some("right"),
                Some("just" | "dist") => Some("justify"),
                Some("l") => Some("left"),
                _ => None,
            },
            left: emu(n, "marL").map(|v| v.clamp(0.0, 1000.0)),
            first: emu(n, "indent").map(|v| v.clamp(-500.0, 500.0)),
            before: spacing(n.kid("spcBef")),
            after: spacing(n.kid("spcAft")),
            line: spacing(n.kid("lnSpc")),
            bullet: n
                .kid("buNone")
                .map(|_| Bullet::None)
                .or_else(|| n.kid("buAutoNum").map(auto))
                .or_else(|| n.kid("buChar").map(sign))
                .or_else(|| n.kid("buBlip").map(sign)),
            ..Self::run(n.kid("defRPr"), theme)
        }
    }

    fn under(&self, top: &Self) -> Self {
        macro_rules! pick {
            ($($f:ident),+) => { Self { $($f: top.$f.clone().or_else(|| self.$f.clone())),+ } };
        }
        pick!(
            align, left, first, before, after, line, bullet, bold, italic, underline, strike, vert,
            caps, size, color, font
        )
    }

    fn doc_run(&self, text: &str, scale: f32) -> DocRun {
        DocRun {
            text: text.to_string(),
            bold: self.bold.unwrap_or(false),
            italic: self.italic.unwrap_or(false),
            underline: self.underline.unwrap_or(false),
            strike: self.strike.unwrap_or(false),
            size_pt: Some(self.size.unwrap_or(18.0) * scale),
            color: self.color.clone(),
            font_family: self.font.as_deref().map(font_family),
            font: self.font.clone(),
            vert: self.vert.filter(|v| *v != 0.0).map(|v| match v > 0.0 {
                true => "super",
                false => "sub",
            }),
            caps: self.caps.filter(|c| *c).map(|_| "all"),
            ..Default::default()
        }
    }
}

/// The nine levels of an `lstStyle` or of one of the master's text styles.
type Levels = [Level; 9];

fn levels(n: Option<&Node>, theme: &Palette) -> Levels {
    std::array::from_fn(|i| {
        let own = n.and_then(|n| n.kid(&format!("lvl{}pPr", i + 1)));
        let base = Level::para(n.and_then(|n| n.kid("defPPr")), theme);
        base.under(&Level::para(own, theme))
    })
}

fn over(low: &Levels, top: &Levels) -> Levels {
    std::array::from_fn(|i| low[i].under(&top[i]))
}

// ---------------------------------------------------------------------- deck

/// A slide, layout or master with what belongs to it.
struct Part {
    root: Node,
    rels: Rels,
}

impl Part {
    fn tree(&self) -> Option<&Node> {
        self.root.kids.first()?.path(&["cSld", "spTree"])
    }
}

struct Reader<'a> {
    path: &'a Path,
    parts: HashMap<String, Option<Rc<Part>>>,
    /// Image by its place in the file, to its index in `images`.
    seen: HashMap<String, i32>,
    images: Vec<String>,
    budget: usize,
    table_styles: Option<Node>,
}

impl Reader<'_> {
    fn part(&mut self, name: &str) -> Option<Rc<Part>> {
        if let Some(p) = self.parts.get(name) {
            return p.clone();
        }
        let read = || {
            let xml = archive::read_entry_bytes(self.path, name, MAX_PART_BYTES).ok()?;
            let (dir, file) = name.rsplit_once('/')?;
            let rels = format!("{dir}/_rels/{file}.rels");
            let rels = archive::read_entry_bytes(self.path, &rels, 1024 * 1024);
            Some(Rc::new(Part {
                root: Node::parse(&xml).ok()?,
                rels: rels.map(|b| parse_rels(&b, dir)).unwrap_or_default(),
            }))
        };
        let part = read();
        self.parts.insert(name.to_string(), part.clone());
        part
    }

    fn related(&mut self, part: &Part, folder: &str) -> Option<(String, Rc<Part>)> {
        let mut targets = part.rels.targets.values();
        let name = targets.find(|t| t.contains(folder))?.clone();
        let found = self.part(&name)?;
        Some((name, found))
    }

    fn image(&mut self, blip: Option<&Node>, rels: &Rels) -> Option<i32> {
        let name = rels.images.get(blip?.rel()?)?;
        if let Some(i) = self.seen.get(name) {
            return Some(*i);
        }
        let bytes = archive::read_entry_bytes(self.path, name, self.budget).ok();
        let url = bytes.and_then(|b| {
            let url = image_data_url(name, &b)?;
            self.budget -= b.len().min(self.budget);
            Some(url)
        });
        let index = url.map_or(-1, |url| {
            self.images.push(url);
            self.images.len() as i32 - 1
        });
        self.seen.insert(name.clone(), index);
        Some(index)
    }
}

/// Moves and scales what is inside a group to its place on the slide.
#[derive(Clone, Copy)]
struct Place {
    scale: [f32; 2],
    shift: [f32; 2],
}

struct Slide<'a, 'b> {
    reader: &'a mut Reader<'b>,
    theme: Palette,
    /// The layout and the master, where placeholders look for what they lack.
    above: Vec<Rc<Part>>,
    other: Levels,
    title: Levels,
    body: Levels,
    number: usize,
    shapes: Vec<SlideShape>,
    heading: String,
}

fn placeholder(sp: &Node) -> Option<&Node> {
    sp.kids.iter().find_map(|k| k.path(&["nvPr", "ph"]))
}

fn kind_of(ph: &Node) -> &str {
    match ph.attr("type").unwrap_or("body") {
        "ctrTitle" => "title",
        "subTitle" | "obj" | "tbl" | "chart" | "dgm" | "media" => "body",
        other => other,
    }
}

fn matching<'n>(part: &'n Part, ph: &Node) -> Option<&'n Node> {
    let all = || {
        let shapes = part.tree().map(|t| &t.kids[..]).unwrap_or_default();
        shapes.iter().filter_map(|s| Some((s, placeholder(s)?)))
    };
    let idx = ph.attr("idx");
    all()
        .find(|(_, p)| idx.is_some() && p.attr("idx") == idx)
        .or_else(|| all().find(|(_, p)| p.attr("type") == ph.attr("type")))
        .or_else(|| all().find(|(_, p)| kind_of(p) == kind_of(ph)))
        .map(|(s, _)| s)
}

fn gradient(n: &Node, theme: &Palette) -> Option<String> {
    let mut stops: Vec<(f32, String)> = n
        .kid("gsLst")?
        .kids
        .iter()
        .filter_map(|s| Some((s.num("pos")? / 1000.0, theme.color(s)?)))
        .collect();
    stops.sort_by(|a, b| a.0.total_cmp(&b.0));
    let list: Vec<String> = stops.iter().map(|(p, c)| format!("{c} {p}%")).collect();
    if list.len() < 2 {
        return stops.pop().map(|s| s.1);
    }
    if n.kid("path").is_some() {
        return Some(format!("radial-gradient({})", list.join(", ")));
    }
    // Office counts from "to the right", CSS from "up".
    let angle = n.kid("lin").and_then(|l| l.num("ang")).unwrap_or(0.0) / 60_000.0 + 90.0;
    Some(format!("linear-gradient({angle}deg, {})", list.join(", ")))
}

/// `Some("")` means "explicitly nothing".
fn fill(n: &Node, theme: &Palette) -> Option<String> {
    n.kids.iter().find_map(|k| match &*k.name {
        "noFill" => Some(String::new()),
        "solidFill" => theme.color(k),
        "gradFill" => gradient(k, theme),
        "pattFill" => theme.color(k.kid("fgClr")?),
        _ => None,
    })
}

fn line(n: &Node, theme: &Palette) -> Option<(f32, &'static str, String)> {
    let color = match fill(n, theme) {
        Some(c) if c.is_empty() || c.contains('(') => return Some((0.0, "", String::new())),
        Some(c) => c,
        None => String::new(),
    };
    let style = match n.val("prstDash") {
        None | Some("solid") => "solid",
        Some(d) if d.to_ascii_lowercase().contains("dash") => "dashed",
        Some(_) => "dotted",
    };
    let width = emu(n, "w").unwrap_or(0.75).clamp(0.25, 80.0);
    Some((width, style, color))
}

/// A hand drawn shape as SVG path data.
fn svg_path(n: &Node) -> Option<(f32, f32, String)> {
    let path = n.path(&["pathLst", "path"])?;
    let (w, h) = (path.num("w")?, path.num("h")?);
    let mut d = String::new();
    let mut at = (0.0f32, 0.0f32);
    for step in &path.kids {
        let points: Vec<(f32, f32)> = step
            .kids
            .iter()
            .filter_map(|p| Some((p.num("x")?, p.num("y")?)))
            .collect();
        let op = match (&*step.name, points.len()) {
            ("moveTo", 1) => "M",
            ("lnTo", 1) => "L",
            ("cubicBezTo", 3) => "C",
            ("quadBezTo", 2) => "Q",
            ("close", _) => "Z",
            ("arcTo", _) => {
                let num = |k: &str| step.num(k).unwrap_or(0.0);
                let (rx, ry) = (num("wR"), num("hR"));
                let start = (num("stAng") / 60_000.0).to_radians();
                let turn = (num("swAng") / 60_000.0).clamp(-359.9, 359.9);
                let end = start + turn.to_radians();
                at = (
                    at.0 + rx * (end.cos() - start.cos()),
                    at.1 + ry * (end.sin() - start.sin()),
                );
                let (big, sweep) = ((turn.abs() > 180.0) as u8, (turn > 0.0) as u8);
                d.push_str(&format!("A{rx} {ry} 0 {big} {sweep} {} {}", at.0, at.1));
                continue;
            }
            _ => continue,
        };
        d.push_str(op);
        for (x, y) in points {
            d.push_str(&format!("{x} {y} "));
            at = (x, y);
        }
        if d.len() > 400_000 {
            return None;
        }
    }
    (w > 0.0 && h > 0.0 && !d.is_empty()).then_some((w, h, d))
}

fn auto_number(kind: &str, n: u32) -> String {
    let format = if kind.starts_with("alphaLc") {
        "lowerLetter"
    } else if kind.starts_with("alphaUc") {
        "upperLetter"
    } else if kind.starts_with("romanLc") {
        "lowerRoman"
    } else if kind.starts_with("romanUc") {
        "upperRoman"
    } else {
        "decimal"
    };
    let n = number_text(n, format);
    if kind.ends_with("ParenBoth") {
        format!("({n})")
    } else if kind.ends_with("ParenR") {
        format!("{n})")
    } else if kind.ends_with("Plain") {
        n
    } else {
        format!("{n}.")
    }
}

impl Slide<'_, '_> {
    fn text(&self, body: &Node, style: &Levels, boxes: &[&Node], rels: &Rels) -> SlideText {
        let prop = |key: &str| boxes.iter().rev().find_map(|b| b.attr(key));
        let num = |key: &str, default: f32| {
            let v = boxes.iter().rev().find_map(|b| emu(b, key));
            v.unwrap_or(default).clamp(0.0, 500.0)
        };
        let fit = body.path(&["bodyPr", "normAutofit"]);
        let scale = fit.and_then(|f| f.num("fontScale")).unwrap_or(100_000.0) / 100_000.0;
        let tighter = fit.and_then(|f| f.num("lnSpcReduction")).unwrap_or(0.0) / 100_000.0;
        let own = levels(body.kid("lstStyle"), &self.theme);
        let style = over(style, &own);
        let mut counters: BTreeMap<usize, (String, u32)> = BTreeMap::new();
        let mut paras = Vec::new();
        for p in body.kids.iter().filter(|k| &*k.name == "p") {
            let ppr = p.kid("pPr");
            let level = ppr.and_then(|n| n.attr("lvl")?.parse::<usize>().ok());
            let level = level.unwrap_or(0).min(8);
            let look = style[level].under(&Level::para(ppr, &self.theme));
            let mut runs: Vec<DocRun> = Vec::new();
            let mut first_look = None;
            for r in &p.kids {
                let props = look.under(&Level::run(r.kid("rPr"), &self.theme));
                let text = match &*r.name {
                    "r" | "fld" => {
                        let number = r.attr("type") == Some("slidenum");
                        let own = r.kid("t").map(|t| t.text.clone()).unwrap_or_default();
                        if number {
                            self.number.to_string()
                        } else {
                            own
                        }
                    }
                    "br" => "\n".to_string(),
                    _ => continue,
                };
                let mut run = props.doc_run(&text, scale);
                let link = r.path(&["rPr", "hlinkClick"]).and_then(Node::rel);
                run.href = link.and_then(|id| rels.links.get(id)).cloned();
                first_look.get_or_insert(props);
                match runs.last_mut() {
                    Some(last) if last.same_look(&run) => last.text.push_str(&run.text),
                    _ => runs.push(run),
                }
            }
            let mark = look.under(&Level::run(p.kid("endParaRPr"), &self.theme));
            let size = runs.first().and_then(|r| r.size_pt);
            let size = size.unwrap_or(mark.size.unwrap_or(18.0) * scale);
            let empty = runs.iter().all(|r| r.text.trim().is_empty());
            counters.retain(|l, _| *l <= level);
            let label = match look.bullet.as_ref().filter(|_| !empty) {
                Some(Bullet::Auto(kind, start)) => {
                    let base = start.saturating_sub(1);
                    let entry = counters.entry(level).or_insert((kind.clone(), base));
                    if entry.0 != *kind {
                        *entry = (kind.clone(), base);
                    }
                    entry.1 = entry.1.saturating_add(1);
                    Some(auto_number(kind, entry.1))
                }
                Some(Bullet::Char(sign, font)) => {
                    counters.remove(&level);
                    let signs = sign.chars().map(|c| super::docx_props::symbol(c, font));
                    Some(signs.collect())
                }
                _ => {
                    if !empty {
                        counters.remove(&level);
                    }
                    None
                }
            };
            let gap = |v: Option<f32>| match v.unwrap_or(0.0) {
                v if v < 0.0 => -v * size * 1.2,
                v => v * scale,
            };
            let (line, line_pt) = match look.line {
                Some(v) if v < 0.0 => (Some((-v - tighter).clamp(0.3, 5.0)), None),
                Some(v) => (None, Some(v)),
                None => (Some(1.0 - tighter), None),
            };
            paras.push(SlidePara {
                align: look.align.filter(|a| *a != "left"),
                left_pt: look.left.unwrap_or(0.0),
                first_pt: look.first.unwrap_or(0.0),
                before_pt: if paras.is_empty() {
                    0.0
                } else {
                    gap(look.before)
                },
                after_pt: gap(look.after),
                line: line.filter(|l| *l != 1.0),
                line_pt,
                label: label.map(|t: String| DocRun {
                    underline: false,
                    font: None,
                    font_family: None,
                    ..first_look.unwrap_or(look).doc_run(&t, scale)
                }),
                runs,
                mark_pt: Some(size),
            });
        }
        SlideText {
            paras,
            anchor: match prop("anchor") {
                Some("ctr") => "middle",
                Some("b") => "bottom",
                _ => "top",
            },
            inset: [
                num("tIns", 3.6),
                num("rIns", 7.2),
                num("bIns", 3.6),
                num("lIns", 7.2),
            ],
            no_wrap: prop("wrap") == Some("none"),
            turned: match prop("vert") {
                Some("vert" | "eaVert") => Some(90),
                Some("vert270") => Some(-90),
                _ => None,
            },
        }
    }

    fn table(&self, tbl: &Node, rels: &Rels) -> SlideTable {
        let pr = tbl.kid("tblPr");
        let flag = |key: &str| pr.is_some_and(|p| matches!(p.attr(key), Some("1" | "true")));
        let id = pr.and_then(|p| p.kid("tableStyleId"));
        let id = id.map(|i| i.text.trim().to_string()).unwrap_or_default();
        let styles = self.reader.table_styles.as_ref();
        let custom = styles.and_then(|s| {
            let all = s.kids.first()?;
            all.kids.iter().find(|k| k.attr("styleId") == Some(&id))
        });
        // What Office calls "Medium Style 2"; it is the default and often left out.
        let medium = custom.is_none() && id.eq_ignore_ascii_case(MEDIUM_STYLE_2);
        let accent = |tint: f32| {
            let c = self.theme.named("accent1").unwrap_or([0.31, 0.51, 0.74]);
            super::colors::to_hex(super::colors::tinted(c, tint))
        };
        let part = |name: &str| custom.and_then(|s| s.kid(name));
        let part_fill = |name: &str| {
            let f = part(name)?.path(&["tcStyle", "fill"])?;
            fill(f, &self.theme)
        };
        let white = || Some("#FFFFFF".to_string());
        let mut out = SlideTable::default();
        let grid = tbl.kid("tblGrid").map(|g| &g.kids[..]).unwrap_or_default();
        out.cols = grid.iter().filter_map(|c| emu(c, "w")).collect();
        let trs = tbl.kids.iter().filter(|k| &*k.name == "tr");
        for (r, tr) in trs.take(300).enumerate() {
            let head = r == 0 && flag("firstRow");
            let band = flag("bandRow") && (r + usize::from(!flag("firstRow"))) % 2 == 1;
            let mut base = self.other.clone();
            let by_style = part(if head { "firstRow" } else { "wholeTbl" });
            let words = by_style.and_then(|s| s.kid("tcTxStyle"));
            for l in &mut base {
                if medium {
                    l.bold = Some(head);
                    l.color = if head { white() } else { l.color.clone() };
                }
                if let Some(w) = words {
                    l.bold = w.attr("b").map(|b| b == "on").or(l.bold);
                    l.color = self.theme.color(w).or(l.color.take());
                }
            }
            let styled = if medium {
                Some(accent(match (head, band) {
                    (true, _) => 0.0,
                    (_, true) => 0.6,
                    _ => 0.8,
                }))
            } else {
                let own = match (head, band) {
                    (true, _) => part_fill("firstRow"),
                    (_, true) => part_fill("band1H"),
                    _ => None,
                };
                own.or_else(|| part_fill("wholeTbl"))
            };
            let mut row = Vec::new();
            for tc in tr.kids.iter().filter(|k| &*k.name == "tc") {
                let covered = |k: &str| matches!(tc.attr(k), Some("1" | "true"));
                if covered("hMerge") || covered("vMerge") {
                    continue;
                }
                let span = |k: &str| tc.attr(k).and_then(|v| v.parse().ok()).unwrap_or(1);
                let pr = tc.kid("tcPr");
                let own = pr.and_then(|p| fill(p, &self.theme));
                let borders = ["lnT", "lnR", "lnB", "lnL"].map(|side| {
                    let drawn = pr.and_then(|p| line(p.kid(side)?, &self.theme));
                    match drawn {
                        Some((w, s, c)) if w > 0.0 && !c.is_empty() => format!("{w}pt {s} {c}"),
                        Some(_) => String::new(),
                        None if medium => "1pt solid #FFFFFF".into(),
                        None if custom.is_some() || id.is_empty() => String::new(),
                        None => "0.75pt solid #8A8A8A".into(),
                    }
                });
                // The table cell has its own names for the margins of a text box.
                let mut text = tc.kid("txBody").map_or_else(SlideText::default, |b| {
                    self.text(b, &base, &pr.into_iter().collect::<Vec<_>>(), rels)
                });
                let margin = |k: &str, d: f32| pr.and_then(|p| emu(p, k)).unwrap_or(d);
                text.inset = [
                    margin("marT", 3.6),
                    margin("marR", 7.2),
                    margin("marB", 3.6),
                    margin("marL", 7.2),
                ];
                row.push(SlideCell {
                    text,
                    cols: span("gridSpan"),
                    rows: span("rowSpan"),
                    fill: own.or_else(|| styled.clone()).filter(|f| !f.is_empty()),
                    borders,
                });
            }
            out.rows.push(row);
            out.heights
                .push(emu(tr, "h").unwrap_or(0.0).clamp(0.0, 2000.0));
        }
        out
    }

    /// Shapes of the slide itself, or only the decoration of what is above it.
    fn walk(&mut self, tree: &Node, rels: &Rels, place: Place, decoration: bool, depth: u8) {
        for n in &tree.kids {
            if self.shapes.len() >= MAX_SHAPES || depth > 12 {
                return;
            }
            let n = if &*n.name == "AlternateContent" {
                let known = ["sp", "pic", "grpSp", "graphicFrame", "cxnSp"];
                let usable = |n: &&Node| n.kids.iter().any(|k| known.contains(&&*k.name));
                let choice = n.kid("Choice").filter(usable).or(n.kid("Fallback"));
                if let Some(c) = choice {
                    self.walk(c, rels, place, decoration, depth + 1);
                }
                continue;
            } else {
                n
            };
            if !matches!(&*n.name, "sp" | "pic" | "grpSp" | "graphicFrame" | "cxnSp") {
                continue;
            }
            let about = n.kids.iter().find_map(|k| k.kid("cNvPr"));
            let hidden = about.is_some_and(|a| matches!(a.attr("hidden"), Some("1" | "true")));
            let ph = placeholder(n);
            if hidden || (decoration && ph.is_some()) {
                continue;
            }
            if &*n.name == "grpSp" {
                let x = n.path(&["grpSpPr", "xfrm"]);
                let pair = |name: &str, a: &str, b: &str| {
                    let n = x?.kid(name)?;
                    Some([emu(n, a)?, emu(n, b)?])
                };
                let mut inner = place;
                if let (Some(off), Some(ext), Some(from), Some(size)) = (
                    pair("off", "x", "y"),
                    pair("ext", "cx", "cy"),
                    pair("chOff", "x", "y"),
                    pair("chExt", "cx", "cy"),
                ) {
                    for i in 0..2 {
                        let s = if size[i] > 0.0 { ext[i] / size[i] } else { 1.0 };
                        inner.scale[i] = place.scale[i] * s;
                        inner.shift[i] = place.shift[i] + (off[i] - from[i] * s) * place.scale[i];
                    }
                }
                self.walk(n, rels, inner, decoration, depth + 1);
                continue;
            }
            self.shape(n, ph, rels, place);
        }
    }

    fn shape(&mut self, n: &Node, ph: Option<&Node>, rels: &Rels, place: Place) {
        let above: Vec<Rc<Part>> = self.above.clone();
        // From the master up to the slide, so later ones win.
        let mut chain: Vec<&Node> = match ph {
            Some(ph) => above.iter().rev().filter_map(|p| matching(p, ph)).collect(),
            None => Vec::new(),
        };
        chain.push(n);
        let own_props = n.kid("spPr");
        fn xfrm(n: &Node) -> Option<&Node> {
            n.path(&["spPr", "xfrm"]).or_else(|| n.kid("xfrm"))
        }
        let Some(x) = chain
            .iter()
            .rev()
            .find_map(|n| xfrm(n).filter(|x| x.kid("ext").is_some()))
        else {
            return;
        };
        let get = |name: &str, key: &str| x.kid(name).and_then(|n| emu(n, key)).unwrap_or(0.0);
        let mut out = SlideShape {
            at: [
                get("off", "x") * place.scale[0] + place.shift[0],
                get("off", "y") * place.scale[1] + place.shift[1],
                get("ext", "cx") * place.scale[0],
                get("ext", "cy") * place.scale[1],
            ],
            geom: "rect".into(),
            ..Default::default()
        };
        let turn = x.num("rot").unwrap_or(0.0) / 60_000.0;
        out.turn = (turn != 0.0).then_some(turn);
        let flip = ["flipH", "flipV"].map(|k| matches!(x.attr(k), Some("1" | "true")));
        out.flip = (flip[0] || flip[1]).then_some(flip);
        let about = n.kids.iter().find_map(|k| k.kid("cNvPr"));
        let alt = about.and_then(|a| a.attr("descr")).unwrap_or_default();
        out.alt = alt.chars().take(300).collect();

        if &*n.name == "graphicFrame" {
            let data = n.path(&["graphic", "graphicData"]);
            if let Some(tbl) = data.and_then(|d| d.kid("tbl")) {
                out.table = Some(self.table(tbl, rels));
            } else if let Some(pic) = data.and_then(|d| d.find("pic")) {
                // An embedded object brings a picture of itself.
                let blip = pic.path(&["blipFill", "blip"]);
                out.image = self.reader.image(blip, rels).or(Some(-1));
            } else {
                let uri = data.and_then(|d| d.attr("uri")).unwrap_or_default();
                let chart = uri.contains("/chart");
                out.missing = Some(if chart { "chart" } else { "diagram" });
            }
            self.shapes.push(out);
            return;
        }

        let refs = n.kid("style");
        let by_ref = |name: &str| {
            let r = refs?.kid(name)?;
            let used = r.attr("idx").is_some_and(|i| i != "0");
            self.theme.color(r).filter(|_| used)
        };
        let props = || chain.iter().rev().filter_map(|n| n.kid("spPr"));
        let blips = n.kid("blipFill").or_else(|| own_props?.kid("blipFill"));
        let filled = props().find_map(|p| fill(p, &self.theme));
        out.fill = filled
            .or_else(|| by_ref("fillRef"))
            .filter(|f| !f.is_empty() && &*n.name != "cxnSp");
        let drawn = props().find_map(|p| line(p.kid("ln")?, &self.theme));
        out.line = match (drawn, by_ref("lnRef")) {
            (Some((w, style, c)), by_ref) if w > 0.0 => {
                let c = Some(c).filter(|c| !c.is_empty()).or(by_ref);
                c.map(|c| (w, style, c))
            }
            (Some(_), _) => None,
            (None, by_ref) => by_ref.map(|c| (1.0, "solid", c)),
        };
        if let Some(g) = props().find_map(|p| p.kid("prstGeom")) {
            out.geom = g.attr("prst").unwrap_or("rect").to_string();
            let adjust = g.path(&["avLst", "gd"]).and_then(|a| a.attr("fmla"));
            let adjust = adjust.and_then(|f| f.strip_prefix("val ")?.parse::<f32>().ok());
            if out.geom.starts_with("round") {
                out.round = Some((adjust.unwrap_or(16_667.0) / 100_000.0).clamp(0.0, 0.5));
            }
        } else if let Some(g) = props().find_map(|p| p.kid("custGeom")) {
            out.path = svg_path(g);
            out.geom = if out.path.is_some() { "path" } else { "rect" }.into();
        }
        if let Some(b) = blips {
            out.image = self.reader.image(b.kid("blip"), rels).or(Some(-1));
            out.crop = b.kid("srcRect").map(|r| {
                ["t", "r", "b", "l"]
                    .map(|k| (r.num(k).unwrap_or(0.0) / 100_000.0).clamp(-1.0, 0.95))
            });
        }

        if let Some(body) = n.kid("txBody") {
            let kind = ph.map(kind_of);
            let mut style = match kind {
                Some("title") => self.title.clone(),
                Some("body") => self.body.clone(),
                _ => self.other.clone(),
            };
            if let Some(c) = refs.and_then(|r| self.theme.color(r.kid("fontRef")?)) {
                for l in &mut style {
                    l.color = Some(c.clone());
                }
            }
            let bodies = || chain.iter().filter_map(|n| n.kid("txBody"));
            for b in chain[..chain.len().saturating_sub(1)]
                .iter()
                .filter_map(|n| n.kid("txBody"))
            {
                style = over(&style, &levels(b.kid("lstStyle"), &self.theme));
            }
            let boxes: Vec<&Node> = bodies().filter_map(|b| b.kid("bodyPr")).collect();
            let text = self.text(body, &style, &boxes, rels);
            let has_text = text.paras.iter().any(|p| !p.runs.is_empty());
            if has_text && kind == Some("title") && self.heading.is_empty() {
                let runs = text.paras.iter().flat_map(|p| &p.runs);
                self.heading = runs.map(|r| r.text.as_str()).collect();
            }
            out.text = has_text.then_some(text);
        }
        let visible =
            out.text.is_some() || out.image.is_some() || out.fill.is_some() || out.line.is_some();
        if visible {
            self.shapes.push(out);
        }
    }
}

const MEDIUM_STYLE_2: &str = "{5C22544A-7EE6-4342-B048-85BDC9FD1C3A}";

/// The slides in the order they are shown.
fn slide_list(path: &Path, deck: &Node, rels: &Rels) -> Vec<String> {
    let ids = deck.find("sldIdLst").map(|l| &l.kids[..]);
    let listed: Vec<String> = ids
        .unwrap_or_default()
        .iter()
        .filter_map(|s| rels.targets.get(s.rel()?).cloned())
        .collect();
    if !listed.is_empty() {
        return listed;
    }
    let entries = archive::list_entries(path).unwrap_or_default();
    let mut found: Vec<(u32, String)> = entries
        .into_iter()
        .filter_map(|e| {
            let n = e
                .name
                .strip_prefix("ppt/slides/slide")?
                .strip_suffix(".xml")?;
            Some((n.parse().ok()?, e.name.clone()))
        })
        .collect();
    found.sort();
    found.into_iter().map(|f| f.1).collect()
}

pub fn parse_pptx(path: &Path) -> Result<Deck, String> {
    let mut reader = Reader {
        path,
        parts: HashMap::new(),
        seen: HashMap::new(),
        images: Vec::new(),
        budget: MAX_IMAGE_BYTES,
        table_styles: archive::read_entry_bytes(path, "ppt/tableStyles.xml", MAX_PART_BYTES)
            .ok()
            .and_then(|b| Node::parse(&b).ok()),
    };
    let main = reader.part("ppt/presentation.xml").unwrap_or_else(|| {
        Rc::new(Part {
            root: Node::default(),
            rels: Rels::default(),
        })
    });
    let names = slide_list(path, &main.root, &main.rels);
    if names.is_empty() {
        return Err("missing slides".into());
    }
    let size = |key: &str, default: f32| {
        let v = main.root.find("sldSz").and_then(|s| emu(s, key));
        v.unwrap_or(default).clamp(50.0, 4000.0)
    };
    let mut deck = Deck {
        width_pt: size("cx", 720.0),
        height_pt: size("cy", 540.0),
        truncated: names.len() > MAX_SLIDES,
        ..Default::default()
    };
    let mut palettes: HashMap<String, Palette> = HashMap::new();
    for (i, name) in names.iter().take(MAX_SLIDES).enumerate() {
        let number = i + 1;
        let Some(slide) = reader.part(name) else {
            // Keep the numbering right even when one slide cannot be read.
            deck.slides.push(SlideData {
                number,
                ..Default::default()
            });
            continue;
        };
        let layout = reader.related(&slide, "slideLayouts/").map(|p| p.1);
        let master = layout
            .as_ref()
            .and_then(|l| reader.related(l, "slideMasters/"));
        let (master_name, master) = master.unzip();
        let key = master_name.unwrap_or_default();
        let mut theme = match palettes.get(&key) {
            Some(p) => p.clone(),
            None => {
                let mut targets = master.iter().flat_map(|m| m.rels.targets.values());
                let file = targets.find(|t| t.contains("theme/"));
                let file = file.map_or("ppt/theme/theme1.xml", String::as_str);
                let xml = archive::read_entry_bytes(path, file, MAX_PART_BYTES);
                let mut p = xml.map(|b| Palette::read(&b)).unwrap_or_default();
                if let Some(map) = master
                    .as_ref()
                    .and_then(|m| m.root.kids.first()?.kid("clrMap"))
                {
                    p.remap(map);
                }
                palettes.insert(key, p.clone());
                p
            }
        };
        for part in layout.iter().chain([&slide]) {
            let own = part.root.kids.first();
            let own = own.and_then(|r| r.path(&["clrMapOvr", "overrideClrMapping"]));
            if let Some(map) = own {
                theme.remap(map);
            }
        }
        let above: Vec<Rc<Part>> = layout.iter().chain(&master).cloned().collect();
        let styles = master
            .as_ref()
            .and_then(|m| m.root.kids.first()?.kid("txStyles"));
        let list = |name: &str| levels(styles.and_then(|s| s.kid(name)), &theme);
        let default = levels(main.root.find("defaultTextStyle"), &theme);
        let mut view = Slide {
            other: over(&default, &list("otherStyle")),
            title: list("titleStyle"),
            body: list("bodyStyle"),
            reader: &mut reader,
            theme,
            above,
            number,
            shapes: Vec::new(),
            heading: String::new(),
        };

        let mut data = SlideData {
            number,
            ..Default::default()
        };
        for part in [&slide].into_iter().chain(&layout).chain(&master) {
            let root = part.root.kids.first();
            let Some(bg) = root.and_then(|r| r.path(&["cSld", "bg"])) else {
                continue;
            };
            if let Some(pr) = bg.kid("bgPr") {
                data.bg = fill(pr, &view.theme).filter(|f| !f.is_empty());
                let blip = pr.path(&["blipFill", "blip"]);
                data.bg_image = view.reader.image(blip, &part.rels).filter(|i| *i >= 0);
            } else {
                data.bg = bg.kid("bgRef").and_then(|r| view.theme.color(r));
            }
            break;
        }

        let place = Place {
            scale: [1.0; 2],
            shift: [0.0; 2],
        };
        let shows = |p: &Part| {
            let v = p.root.kids.first().and_then(|r| r.attr("showMasterSp"));
            !matches!(v, Some("0" | "false"))
        };
        let layout_shows = layout.as_ref().is_some_and(|l| shows(l));
        for (part, visible) in [
            (&master, shows(&slide) && layout_shows),
            (&layout, shows(&slide)),
        ] {
            if let Some(p) = part.as_ref().filter(|_| visible) {
                if let Some(tree) = p.tree() {
                    view.walk(tree, &p.rels, place, true, 0);
                }
            }
        }
        if let Some(tree) = slide.tree() {
            view.walk(tree, &slide.rels, place, false, 0);
        }
        data.hidden = matches!(
            slide.root.kids.first().and_then(|r| r.attr("show")),
            Some("0" | "false")
        );
        data.title = view
            .heading
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        data.shapes = view.shapes;
        deck.slides.push(data);
    }
    deck.images = reader.images;
    Ok(deck)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::archive::tests::build_test_zip;

    const REL: &str = "http://x/";

    fn rels(list: &[(&str, &str, &str)]) -> String {
        let items = list.iter().map(|(id, kind, target)| {
            format!(r#"<Relationship Id="{id}" Type="{REL}{kind}" Target="{target}"/>"#)
        });
        format!(
            "<Relationships>{}</Relationships>",
            items.collect::<String>()
        )
    }

    fn deck(files: &[(&str, String)]) -> Deck {
        let path = std::env::temp_dir().join(format!(
            "zeph-deck-{}-{:?}.pptx",
            std::process::id(),
            std::thread::current().id()
        ));
        let files: Vec<_> = files
            .iter()
            .map(|(n, c)| (*n, c.as_bytes(), true))
            .collect();
        std::fs::write(&path, build_test_zip(&files)).unwrap();
        let out = parse_pptx(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        out
    }

    #[test]
    fn slides_keep_the_order_of_the_presentation_and_inherit_from_their_layout() {
        let slide = |title: &str, body: &str| {
            format!(
                r#"<p:sld xmlns:a="a" xmlns:p="p" xmlns:r="r"><p:cSld><p:spTree>
<p:sp><p:nvSpPr><p:cNvPr id="2" name="t"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:p><a:r><a:t>{title}</a:t></a:r></a:p></p:txBody></p:sp>{body}
</p:spTree></p:cSld></p:sld>"#
            )
        };
        let group = r#"<p:grpSp><p:nvGrpSpPr><p:cNvPr id="5" name="g"/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x="1270000" y="0"/><a:ext cx="2540000" cy="1270000"/><a:chOff x="0" y="0"/><a:chExt cx="1270000" cy="1270000"/></a:xfrm></p:grpSpPr>
<p:sp><p:nvSpPr><p:cNvPr id="6" name="s"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm rot="5400000"><a:off x="127000" y="127000"/><a:ext cx="254000" cy="254000"/></a:xfrm><a:prstGeom prst="ellipse"/><a:solidFill><a:schemeClr val="accent1"/></a:solidFill></p:spPr></p:sp></p:grpSp>
<p:sp><p:nvSpPr><p:cNvPr id="7" name="list"/><p:nvPr/></p:nvSpPr><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12700" cy="12700"/></a:xfrm></p:spPr><p:txBody><a:bodyPr anchor="ctr"/>
<a:p><a:pPr><a:buAutoNum type="alphaLcParenR"/></a:pPr><a:r><a:t>satu</a:t></a:r></a:p><a:p><a:pPr><a:buAutoNum type="alphaLcParenR"/></a:pPr><a:r><a:t>dua</a:t></a:r></a:p></p:txBody></p:sp>"#;
        let layout = r#"<p:sldLayout xmlns:a="a" xmlns:p="p"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:cNvPr id="2" name="t"/><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:spPr><a:xfrm><a:off x="127000" y="254000"/><a:ext cx="1270000" cy="635000"/></a:xfrm></p:spPr><p:txBody><a:bodyPr anchor="b"/><a:p><a:r><a:t>Click to edit</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sldLayout>"#;
        let master = r#"<p:sldMaster xmlns:a="a" xmlns:p="p"><p:cSld><p:bg><p:bgPr><a:solidFill><a:schemeClr val="bg1"/></a:solidFill></p:bgPr></p:bg><p:spTree/></p:cSld><p:clrMap bg1="lt1" tx1="dk1"/><p:txStyles><p:titleStyle><a:lvl1pPr algn="ctr"><a:defRPr sz="4400" b="1"><a:solidFill><a:schemeClr val="tx1"/></a:solidFill></a:defRPr></a:lvl1pPr></p:titleStyle></p:txStyles></p:sldMaster>"#;
        let theme = r#"<a:theme xmlns:a="a"><a:clrScheme><a:dk1><a:srgbClr val="111111"/></a:dk1><a:lt1><a:srgbClr val="FAFAFA"/></a:lt1><a:accent1><a:srgbClr val="336699"/></a:accent1></a:clrScheme></a:theme>"#;
        let to_layout = rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml")]);
        let d = deck(&[
            ("ppt/presentation.xml", r#"<p:presentation xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId2"/><p:sldId id="257" r:id="rId1"/></p:sldIdLst><p:sldSz cx="9144000" cy="5143500"/></p:presentation>"#.into()),
            ("ppt/_rels/presentation.xml.rels", rels(&[("rId1", "slide", "slides/slide1.xml"), ("rId2", "slide", "slides/slide2.xml")])),
            ("ppt/slides/slide1.xml", slide("Kedua", group)),
            ("ppt/slides/slide2.xml", slide("Pertama &amp; utama", "")),
            ("ppt/slides/_rels/slide1.xml.rels", to_layout.clone()),
            ("ppt/slides/_rels/slide2.xml.rels", to_layout),
            ("ppt/slideLayouts/slideLayout1.xml", layout.into()),
            ("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")])),
            ("ppt/slideMasters/slideMaster1.xml", master.into()),
            ("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("rId1", "theme", "../theme/theme1.xml")])),
            ("ppt/theme/theme1.xml", theme.into()),
        ]);
        assert_eq!((d.width_pt, d.height_pt), (720.0, 405.0));
        let titles: Vec<&str> = d.slides.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Pertama & utama", "Kedua"]);
        assert_eq!(d.slides[0].bg.as_deref(), Some("#FAFAFA"));
        assert_eq!(
            d.slides[0].shapes.len(),
            1,
            "prompts of the layout are not shown"
        );
        let title = &d.slides[0].shapes[0];
        assert_eq!(title.at, [10.0, 20.0, 100.0, 50.0]);
        let text = title.text.as_ref().unwrap();
        assert_eq!(
            (text.anchor, text.paras[0].align),
            ("bottom", Some("center"))
        );
        let run = &text.paras[0].runs[0];
        assert_eq!((run.size_pt, run.bold), (Some(44.0), true));
        assert_eq!(run.color.as_deref(), Some("#111111"));

        let dot = &d.slides[1].shapes[1];
        assert_eq!(dot.at, [120.0, 10.0, 40.0, 20.0], "scaled by its group");
        assert_eq!((dot.geom.as_str(), dot.turn), ("ellipse", Some(90.0)));
        assert_eq!(dot.fill.as_deref(), Some("#336699"));
        let list = d.slides[1].shapes[2].text.as_ref().unwrap();
        let labels: Vec<&str> = list
            .paras
            .iter()
            .map(|p| p.label.as_ref().unwrap().text.as_str())
            .collect();
        assert_eq!((list.anchor, labels), ("middle", vec!["a)", "b)"]));
    }

    #[test]
    fn without_a_presentation_part_slides_go_by_number() {
        let slide = |text: &str| {
            format!(
                r#"<p:sld><p:cSld><p:spTree><p:sp><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12700" cy="12700"/></a:xfrm></p:spPr><p:txBody><a:p><a:r><a:t>{text}</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
            )
        };
        let d = deck(&[
            ("ppt/slides/slide10.xml", slide("Ten")),
            ("ppt/slides/slide2.xml", slide("Two")),
        ]);
        let first = |s: &SlideData| {
            s.shapes[0].text.as_ref().unwrap().paras[0].runs[0]
                .text
                .clone()
        };
        assert_eq!(first(&d.slides[0]), "Two");
        assert_eq!(first(&d.slides[1]), "Ten");
    }

    #[test]
    fn drawn_shapes_become_paths() {
        let n = Node::parse(br#"<a:custGeom><a:pathLst><a:path w="100" h="50"><a:moveTo><a:pt x="0" y="0"/></a:moveTo><a:lnTo><a:pt x="100" y="0"/></a:lnTo><a:arcTo wR="10" hR="10" stAng="0" swAng="5400000"/><a:close/></a:path></a:pathLst></a:custGeom>"#).unwrap();
        let (w, h, d) = svg_path(&n.kids[0]).unwrap();
        assert_eq!((w, h), (100.0, 50.0));
        assert!(d.starts_with("M0 0 L100 0 A10 10 0 0 1 90 "), "{d}");
        assert!(d.ends_with('Z'));
    }

    #[test]
    fn zero_start_auto_number_does_not_underflow() {
        let slide = r#"<p:sld><p:cSld><p:spTree><p:sp><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12700" cy="12700"/></a:xfrm></p:spPr><p:txBody><a:p><a:pPr><a:buAutoNum type="arabicPeriod" startAt="0"/></a:pPr><a:r><a:t>First</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#;
        let d = deck(&[("ppt/slides/slide1.xml", slide.to_string())]);
        let label = d.slides[0].shapes[0].text.as_ref().unwrap().paras[0]
            .label
            .as_ref()
            .unwrap();
        assert_eq!(label.text, "1.");
    }

    #[test]
    fn huge_start_auto_number_does_not_wrap() {
        let item = r#"<a:p><a:pPr><a:buAutoNum type="arabicPeriod" startAt="4294967295"/></a:pPr><a:r><a:t>Item</a:t></a:r></a:p>"#;
        let slide = format!(
            r#"<p:sld><p:cSld><p:spTree><p:sp><p:spPr><a:xfrm><a:off x="0" y="0"/><a:ext cx="12700" cy="12700"/></a:xfrm></p:spPr><p:txBody>{item}{item}</p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
        );
        let d = deck(&[("ppt/slides/slide1.xml", slide)]);
        let paras = &d.slides[0].shapes[0].text.as_ref().unwrap().paras;
        assert_eq!(paras[1].label.as_ref().unwrap().text, "4294967295.");
    }
}
