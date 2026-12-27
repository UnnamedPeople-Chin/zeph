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

/// DrawingML ST_PresetColorVal names, including the abbreviated spellings.
fn preset_color(name: &str) -> Rgb {
    let rgb: u32 = match name {
        "aliceBlue" => 0xF0F8FF,
        "antiqueWhite" => 0xFAEBD7,
        "aqua" | "cyan" => 0x00FFFF,
        "aquamarine" => 0x7FFFD4,
        "azure" => 0xF0FFFF,
        "beige" => 0xF5F5DC,
        "bisque" => 0xFFE4C4,
        "black" => 0x000000,
        "blanchedAlmond" => 0xFFEBCD,
        "blue" => 0x0000FF,
        "blueViolet" => 0x8A2BE2,
        "brown" => 0xA52A2A,
        "burlyWood" => 0xDEB887,
        "cadetBlue" => 0x5F9EA0,
        "chartreuse" => 0x7FFF00,
        "chocolate" => 0xD2691E,
        "coral" => 0xFF7F50,
        "cornflowerBlue" => 0x6495ED,
        "cornsilk" => 0xFFF8DC,
        "crimson" => 0xDC143C,
        "darkBlue" | "dkBlue" => 0x00008B,
        "darkCyan" | "dkCyan" => 0x008B8B,
        "darkGoldenrod" | "dkGoldenrod" => 0xB8860B,
        "darkGray" | "darkGrey" | "dkGray" | "dkGrey" => 0xA9A9A9,
        "darkGreen" | "dkGreen" => 0x006400,
        "darkKhaki" | "dkKhaki" => 0xBDB76B,
        "darkMagenta" | "dkMagenta" => 0x8B008B,
        "darkOliveGreen" | "dkOliveGreen" => 0x556B2F,
        "darkOrange" | "dkOrange" => 0xFF8C00,
        "darkOrchid" | "dkOrchid" => 0x9932CC,
        "darkRed" | "dkRed" => 0x8B0000,
        "darkSalmon" | "dkSalmon" => 0xE9967A,
        "darkSeaGreen" | "dkSeaGreen" => 0x8FBC8F,
        "darkSlateBlue" | "dkSlateBlue" => 0x483D8B,
        "darkSlateGray" | "darkSlateGrey" | "dkSlateGray" | "dkSlateGrey" => 0x2F4F4F,
        "darkTurquoise" | "dkTurquoise" => 0x00CED1,
        "darkViolet" | "dkViolet" => 0x9400D3,
        "deepPink" => 0xFF1493,
        "deepSkyBlue" => 0x00BFFF,
        "dimGray" | "dimGrey" => 0x696969,
        "dodgerBlue" => 0x1E90FF,
        "firebrick" => 0xB22222,
        "floralWhite" => 0xFFFAF0,
        "forestGreen" => 0x228B22,
        "fuchsia" | "magenta" => 0xFF00FF,
        "gainsboro" => 0xDCDCDC,
        "ghostWhite" => 0xF8F8FF,
        "gold" => 0xFFD700,
        "goldenrod" => 0xDAA520,
        "gray" | "grey" => 0x808080,
        "green" => 0x008000,
        "greenYellow" => 0xADFF2F,
        "honeydew" => 0xF0FFF0,
        "hotPink" => 0xFF69B4,
        "indianRed" => 0xCD5C5C,
        "indigo" => 0x4B0082,
        "ivory" => 0xFFFFF0,
        "khaki" => 0xF0E68C,
        "lavender" => 0xE6E6FA,
        "lavenderBlush" => 0xFFF0F5,
        "lawnGreen" => 0x7CFC00,
        "lemonChiffon" => 0xFFFACD,
        "lightBlue" | "ltBlue" => 0xADD8E6,
        "lightCoral" | "ltCoral" => 0xF08080,
        "lightCyan" | "ltCyan" => 0xE0FFFF,
        "lightGoldenrodYellow" | "ltGoldenrodYellow" => 0xFAFAD2,
        "lightGray" | "lightGrey" | "ltGray" | "ltGrey" => 0xD3D3D3,
        "lightGreen" | "ltGreen" => 0x90EE90,
        "lightPink" | "ltPink" => 0xFFB6C1,
        "lightSalmon" | "ltSalmon" => 0xFFA07A,
        "lightSeaGreen" | "ltSeaGreen" => 0x20B2AA,
        "lightSkyBlue" | "ltSkyBlue" => 0x87CEFA,
        "lightSlateGray" | "lightSlateGrey" | "ltSlateGray" | "ltSlateGrey" => 0x778899,
        "lightSteelBlue" | "ltSteelBlue" => 0xB0C4DE,
        "lightYellow" | "ltYellow" => 0xFFFFE0,
        "lime" => 0x00FF00,
        "limeGreen" => 0x32CD32,
        "linen" => 0xFAF0E6,
        "maroon" => 0x800000,
        "mediumAquamarine" | "medAquamarine" => 0x66CDAA,
        "mediumBlue" | "medBlue" => 0x0000CD,
        "mediumOrchid" | "medOrchid" => 0xBA55D3,
        "mediumPurple" | "medPurple" => 0x9370DB,
        "mediumSeaGreen" | "medSeaGreen" => 0x3CB371,
        "mediumSlateBlue" | "medSlateBlue" => 0x7B68EE,
        "mediumSpringGreen" | "medSpringGreen" => 0x00FA9A,
        "mediumTurquoise" | "medTurquoise" => 0x48D1CC,
        "mediumVioletRed" | "medVioletRed" => 0xC71585,
        "midnightBlue" => 0x191970,
        "mintCream" => 0xF5FFFA,
        "mistyRose" => 0xFFE4E1,
        "moccasin" => 0xFFE4B5,
        "navajoWhite" => 0xFFDEAD,
        "navy" => 0x000080,
        "oldLace" => 0xFDF5E6,
        "olive" => 0x808000,
        "oliveDrab" => 0x6B8E23,
        "orange" => 0xFFA500,
        "orangeRed" => 0xFF4500,
        "orchid" => 0xDA70D6,
        "paleGoldenrod" => 0xEEE8AA,
        "paleGreen" => 0x98FB98,
        "paleTurquoise" => 0xAFEEEE,
        "paleVioletRed" => 0xDB7093,
        "papayaWhip" => 0xFFEFD5,
        "peachPuff" => 0xFFDAB9,
        "peru" => 0xCD853F,
        "pink" => 0xFFC0CB,
        "plum" => 0xDDA0DD,
        "powderBlue" => 0xB0E0E6,
        "purple" => 0x800080,
        "red" => 0xFF0000,
        "rosyBrown" => 0xBC8F8F,
        "royalBlue" => 0x4169E1,
        "saddleBrown" => 0x8B4513,
        "salmon" => 0xFA8072,
        "sandyBrown" => 0xF4A460,
        "seaGreen" => 0x2E8B57,
        "seaShell" => 0xFFF5EE,
        "sienna" => 0xA0522D,
        "silver" => 0xC0C0C0,
        "skyBlue" => 0x87CEEB,
        "slateBlue" => 0x6A5ACD,
        "slateGray" | "slateGrey" => 0x708090,
        "snow" => 0xFFFAFA,
        "springGreen" => 0x00FF7F,
        "steelBlue" => 0x4682B4,
        "tan" => 0xD2B48C,
        "teal" => 0x008080,
        "thistle" => 0xD8BFD8,
        "tomato" => 0xFF6347,
        "turquoise" => 0x40E0D0,
        "violet" => 0xEE82EE,
        "wheat" => 0xF5DEB3,
        "white" => 0xFFFFFF,
        "whiteSmoke" => 0xF5F5F5,
        "yellow" => 0xFFFF00,
        "yellowGreen" => 0x9ACD32,
        _ => 0x000000,
    };
    let [_, r, g, b] = rgb.to_be_bytes();
    [r, g, b].map(|c| f32::from(c) / 255.0)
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
            "prstClr" => preset_color(val),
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
    fn preset_colours_resolve_names_and_aliases() {
        let p = Palette::default();
        for (name, expected) in [
            ("orange", "#FFA500"),
            ("purple", "#800080"),
            ("cyan", "#00FFFF"),
            ("lightGray", "#D3D3D3"),
            ("ltGray", "#D3D3D3"),
            ("lightGrey", "#D3D3D3"),
            ("darkGreen", "#006400"),
            ("dkGreen", "#006400"),
            ("mediumBlue", "#0000CD"),
            ("medBlue", "#0000CD"),
            ("green", "#008000"),
            ("grey", "#808080"),
            ("unknown", "#000000"),
        ] {
            let xml =
                format!(r#"<a:solidFill xmlns:a="x"><a:prstClr val="{name}"/></a:solidFill>"#);
            let root = Node::parse(xml.as_bytes()).unwrap();
            assert_eq!(p.color(&root.kids[0]).as_deref(), Some(expected), "{name}");
        }
    }

    #[test]
    fn preset_colours_apply_shade_and_alpha() {
        let root = Node::parse(
            br#"<a:solidFill xmlns:a="x"><a:prstClr val="orange"><a:shade val="50000"/><a:alpha val="50000"/></a:prstClr></a:solidFill>"#,
        )
        .unwrap();
        assert_eq!(
            Palette::default().color(&root.kids[0]).as_deref(),
            Some("#80530080")
        );
    }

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
