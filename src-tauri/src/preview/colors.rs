//! Office theme colours: named colours with "lighter 40%" style changes on top.

use super::docx_props::{font_name, hex_color};
use super::xml::Node;
use std::collections::HashMap;

type Rgb = [f32; 3];

#[derive(Default, Clone)]
pub struct Palette {
    colors: HashMap<String, Rgb>,
    /// What a master calls `tx1`, `bg1` and so on in its theme.
    map: HashMap<String, String>,
    pub major: Option<String>,
    pub minor: Option<String>,
}

pub fn parse_hex(raw: &str) -> Option<Rgb> {
    let hex = hex_color(raw)?;
    let part = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).ok();
    Some([part(1)?, part(3)?, part(5)?].map(|c| f32::from(c) / 255.0))
}

pub fn to_hex(c: Rgb) -> String {
    let [r, g, b] = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    format!("#{r:02X}{g:02X}{b:02X}")
}

fn to_hsl([r, g, b]: Rgb) -> Rgb {
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.0;
    let d = max - min;
    if d < 1e-6 {
        return [0.0, 0.0, l];
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    [h / 6.0, s, l]
}

fn from_hsl([h, s, l]: Rgb) -> Rgb {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].map(|n: f32| {
        let k = (n + h * 12.0).rem_euclid(12.0);
        l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

/// Spreadsheets lighten (positive) or darken a theme colour by one number.
pub fn tinted(c: Rgb, tint: f32) -> Rgb {
    let [h, s, l] = to_hsl(c);
    let l = if tint < 0.0 {
        l * (1.0 + tint)
    } else {
        l * (1.0 - tint) + tint
    };
    from_hsl([h, s, l.clamp(0.0, 1.0)])
}

impl Palette {
    pub fn read(theme: &[u8]) -> Self {
        let mut out = Self::default();
        let Ok(root) = Node::parse(theme) else {
            return out;
        };
        for n in root
            .find("clrScheme")
            .map(|s| &s.kids[..])
            .unwrap_or_default()
        {
            let Some(c) = n.kids.first() else { continue };
            let raw = c.attr("lastClr").or_else(|| c.attr("val"));
            if let Some(rgb) = raw.and_then(parse_hex) {
                out.colors.insert(n.name.to_string(), rgb);
            }
        }
        let face = |which: &str| font_name(root.find(which)?.kid("latin")?.attr("typeface")?);
        out.major = face("majorFont");
        out.minor = face("minorFont");
        out
    }

    /// Takes the names from a `clrMap` element.
    pub fn remap(&mut self, n: &Node) {
        for name in ["bg1", "tx1", "bg2", "tx2"] {
            if let Some(to) = n.attr(name) {
                self.map.insert(name.to_string(), to.to_string());
            }
        }
    }

    pub fn named(&self, name: &str) -> Option<Rgb> {
        let mapped = self.map.get(name).map(String::as_str);
        let name = mapped.unwrap_or(match name {
            "bg1" => "lt1",
            "tx1" => "dk1",
            "bg2" => "lt2",
            "tx2" => "dk2",
            other => other,
        });
        let fallback = || match name {
            "lt1" => Some([1.0; 3]),
            "dk1" => Some([0.0; 3]),
            _ => None,
        };
        self.colors.get(name).copied().or_else(fallback)
    }

    /// The colour inside a fill, line or reference element. `ph` is what the
    /// placeholder colour of a theme stands for.
    pub fn color(&self, holder: &Node) -> Option<String> {
        let n = holder.kids.iter().find(|k| k.name.ends_with("Clr"))?;
        let val = n.attr("val").unwrap_or_default();
        let mut c = match &*n.name {
            "srgbClr" => parse_hex(val)?,
            "schemeClr" => self.named(val)?,
            "sysClr" => parse_hex(n.attr("lastClr")?)?,
            "prstClr" => match val {
                "white" => [1.0; 3],
                "red" => [1.0, 0.0, 0.0],
                "green" => [0.0, 0.5, 0.0],
                "blue" => [0.0, 0.0, 1.0],
                "yellow" => [1.0, 1.0, 0.0],
                "gray" | "grey" => [0.5; 3],
                _ => [0.0; 3],
            },
            "scrgbClr" => ["r", "g", "b"].map(|k| n.num(k).unwrap_or(0.0) / 100_000.0),
            _ => return None,
        };
        let mut alpha = 1.0;
        for m in &n.kids {
            let v = m.num("val").unwrap_or(100_000.0) / 100_000.0;
            match &*m.name {
                "alpha" => alpha = v.clamp(0.0, 1.0),
                "tint" => c = c.map(|x| x * v + 1.0 - v),
                "shade" => c = c.map(|x| x * v),
                "lumMod" | "lumOff" | "satMod" => {
                    let [h, s, l] = to_hsl(c);
                    c = from_hsl(match &*m.name {
                        "lumMod" => [h, s, (l * v).clamp(0.0, 1.0)],
                        "lumOff" => [h, s, (l + v).clamp(0.0, 1.0)],
                        _ => [h, (s * v).clamp(0.0, 1.0), l],
                    });
                }
                _ => {}
            }
        }
        let mut hex = to_hex(c);
        if alpha < 0.999 {
            hex.push_str(&format!("{:02X}", (alpha * 255.0).round() as u8));
        }
        Some(hex)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_colours_follow_the_map_and_their_changes() {
        let mut p = Palette::read(
            br#"<a:theme xmlns:a="x"><a:clrScheme><a:dk1><a:sysClr val="windowText" lastClr="000000"/></a:dk1><a:lt1><a:srgbClr val="FFFFFF"/></a:lt1><a:accent1><a:srgbClr val="4472C4"/></a:accent1></a:clrScheme></a:theme>"#,
        );
        let pick = |p: &Palette, xml: &str| {
            p.color(
                &Node::parse(format!("<f xmlns:a='x'>{xml}</f>").as_bytes())
                    .unwrap()
                    .kids[0],
            )
        };
        assert_eq!(
            pick(&p, r#"<a:schemeClr val="tx1"/>"#).as_deref(),
            Some("#000000")
        );
        // "Accent 1, lighter 60%" as Office itself shows it.
        let light = pick(
            &p,
            r#"<a:schemeClr val="accent1"><a:lumMod val="40000"/><a:lumOff val="60000"/></a:schemeClr>"#,
        );
        assert_eq!(light.as_deref(), Some("#B4C7E7"));
        let half = pick(
            &p,
            r#"<a:srgbClr val="ff0000"><a:alpha val="50000"/></a:srgbClr>"#,
        );
        assert_eq!(half.as_deref(), Some("#FF000080"));
        p.remap(&Node::parse(br#"<m bg1="dk1" tx1="lt1"/>"#).unwrap().kids[0]);
        assert_eq!(
            pick(&p, r#"<a:schemeClr val="tx1"/>"#).as_deref(),
            Some("#FFFFFF")
        );
        assert_eq!(to_hex(tinted([0.0; 3], 0.5)), "#808080");
    }
}
