//! The numbers and bullets of a DOCX. The file only says "item of list 5, level
//! 2"; what stands in front of it has to be counted.

use super::docx_props::*;
use super::xml::Node;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone)]
struct Level {
    start: u32,
    format: String,
    text: String,
    para: ParaProps,
    run: RunProps,
    /// The paragraph style that belongs to this level.
    style: Option<String>,
    /// What follows the number when it is not a tab.
    suffix: Option<&'static str>,
}

#[derive(Default)]
pub struct Numbering {
    lists: HashMap<String, HashMap<u8, Level>>,
    /// Number id to its list, and the levels it starts anew.
    nums: HashMap<String, (String, HashMap<u8, u32>)>,
}

fn read_level(n: &Node, theme: &Theme) -> Option<(u8, Level)> {
    let level = n.attr("ilvl")?.parse::<u8>().ok().filter(|l| *l < 9)?;
    let start = n.val("start").and_then(|v| v.parse().ok());
    let level_data = Level {
        start: start.unwrap_or(1),
        format: n.val("numFmt").unwrap_or("decimal").to_string(),
        text: n.val("lvlText").unwrap_or_default().to_string(),
        para: ParaProps::read(n.kid("pPr")),
        run: RunProps::read(n.kid("rPr"), theme),
        style: n.val("pStyle").map(str::to_string),
        suffix: match n.val("suff") {
            Some("space") => Some(" "),
            Some("nothing") => Some(""),
            _ => None,
        },
    };
    Some((level, level_data))
}

impl Numbering {
    pub fn read(xml: &[u8], theme: &Theme) -> Self {
        let mut out = Self::default();
        let Ok(root) = Node::parse(xml) else {
            return out;
        };
        for n in root.kids.iter().flat_map(|r| &r.kids) {
            match &*n.name {
                "abstractNum" => {
                    let levels = n.kids.iter().filter(|k| &*k.name == "lvl");
                    let levels = levels.filter_map(|l| read_level(l, theme)).collect();
                    let id = n.attr("abstractNumId").unwrap_or_default();
                    out.lists.insert(id.to_string(), levels);
                }
                "num" => {
                    let overrides = n.kids.iter().filter(|k| &*k.name == "lvlOverride");
                    let restarts = overrides.filter_map(|o| {
                        let level = o.attr("ilvl")?.parse().ok()?;
                        Some((level, o.val("startOverride")?.parse().ok()?))
                    });
                    let list = n.val("abstractNumId").unwrap_or_default().to_string();
                    let id = n.attr("numId").unwrap_or_default().to_string();
                    out.nums.insert(id, (list, restarts.collect()));
                }
                _ => {}
            }
        }
        out
    }

    fn levels(&self, num: &str) -> Option<&HashMap<u8, Level>> {
        self.lists.get(&self.nums.get(num)?.0)
    }

    /// The level that a list in a style means: the one linked to that style.
    pub fn level_of_style(&self, num: &str, style: &str) -> Option<u8> {
        let mut levels = self.levels(num)?.iter();
        let found = levels.find(|(_, l)| l.style.as_deref() == Some(style));
        found.map(|(level, _)| *level)
    }
}

fn letters(n: u32) -> String {
    let Some(i) = n.checked_sub(1) else {
        return String::new();
    };
    // After z Word repeats the letter: aa, bb, cc.
    let letter = char::from(b'a' + (i % 26) as u8);
    std::iter::repeat_n(letter, (i / 26 + 1).min(20) as usize).collect()
}

fn roman(mut n: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    let mut out = String::new();
    for (value, text) in PARTS {
        while n >= value {
            out.push_str(text);
            n -= value;
        }
    }
    out
}

pub fn number_text(n: u32, format: &str) -> String {
    match format {
        "lowerLetter" => letters(n),
        "upperLetter" => letters(n).to_uppercase(),
        "lowerRoman" => roman(n),
        "upperRoman" => roman(n).to_uppercase(),
        "decimalZero" => format!("{n:02}"),
        "none" => String::new(),
        _ => n.to_string(),
    }
}

/// What has been counted so far while reading a document in order.
#[derive(Default)]
pub struct State {
    /// Per list, the last number of each level.
    counters: HashMap<String, [Option<u32>; 9]>,
    restarted: HashSet<(String, u8)>,
    notes: u32,
    /// Paragraphs read, for the limit.
    pub blocks: usize,
    /// Word left a note of where its pages ended.
    pub paged: bool,
    /// Word ended a page at the start of the table cell being read.
    pub cell_break: bool,
}

impl State {
    pub fn next_note(&mut self) -> u32 {
        self.notes += 1;
        self.notes
    }

    /// The number or bullet of the next item, how its level is indented, and
    /// whether the text follows right behind it.
    pub fn next_label(
        &mut self,
        nums: &Numbering,
        num: &str,
        level: u8,
        base: &RunProps,
    ) -> Option<(DocRun, ParaProps, bool)> {
        let (list, restarts) = nums.nums.get(num)?;
        let levels = nums.levels(num)?;
        let lvl = levels.get(&level)?;
        let at = usize::from(level);
        // A new start counts once, for the first item that uses it.
        let restart = restarts
            .get(&level)
            .filter(|_| self.restarted.insert((num.to_string(), level)));
        let counters = self.counters.entry(list.clone()).or_default();
        counters[at] = Some(match (restart, counters[at]) {
            (Some(start), _) => *start,
            (None, Some(n)) => n.saturating_add(1),
            (None, None) => lvl.start,
        });
        counters[at + 1..].fill(None);

        let mut run = base.under(&lvl.run).run(String::new());
        run.underline = lvl.run.underline.unwrap_or(false);
        if lvl.format == "bullet" {
            let font = lvl.run.font.as_deref().unwrap_or_default();
            run.text = lvl.text.chars().map(|c| bullet(c, font)).collect();
            run.text.push_str(lvl.suffix.unwrap_or_default());
            // The sign is an ordinary character now, so not in the symbol font.
            run.font = None;
            run.font_family = None;
            return Some((run, lvl.para.clone(), lvl.suffix.is_some()));
        }
        let mut chars = lvl.text.chars().peekable();
        while let Some(c) = chars.next() {
            let digit = chars.peek().and_then(|d| d.to_digit(10));
            let Some(which) = digit.filter(|d| c == '%' && *d > 0) else {
                run.text.push(c);
                continue;
            };
            chars.next();
            let which = which as u8 - 1;
            if let Some(l) = levels.get(&which) {
                let n = counters[usize::from(which)].unwrap_or(l.start);
                run.text.push_str(&number_text(n, &l.format));
            }
        }
        run.text.push_str(lvl.suffix.unwrap_or_default());
        Some((run, lvl.para.clone(), lvl.suffix.is_some()))
    }
}

fn bullet(c: char, font: &str) -> char {
    if c == 'o' && font.contains("Courier") {
        '○'
    } else {
        symbol(c, font)
    }
}
