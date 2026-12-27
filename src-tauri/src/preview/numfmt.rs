//! Spreadsheet number formats: turns a stored number into what the sheet shows,
//! such as 45678 into a date or 0.5 into 50%.

use crate::i18n::Lang;

/// How this computer writes numbers and dates, which is what Excel goes by.
#[derive(Debug, Clone)]
pub struct Locale {
    pub decimal: String,
    pub group: String,
    /// A format code, such as `dd/mm/yyyy`.
    pub short_date: String,
    pub lang: Lang,
}

impl Locale {
    pub fn system() -> Self {
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut out = Self {
            decimal: ".".into(),
            group: ",".into(),
            short_date: "yyyy-mm-dd".into(),
            lang: crate::i18n::current(),
        };
        #[cfg(windows)]
        {
            use windows::Win32::Globalization::{
                GetLocaleInfoEx, LOCALE_SDECIMAL, LOCALE_SSHORTDATE, LOCALE_STHOUSAND,
            };
            let read = |kind: u32| {
                let mut buf = [0u16; 80];
                // SAFETY: the buffer outlives the call, a null name is the user's own locale.
                let n =
                    unsafe { GetLocaleInfoEx(windows::core::PCWSTR::null(), kind, Some(&mut buf)) };
                let len = usize::try_from(n).ok()?.checked_sub(1)?;
                Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.is_empty())
            };
            if let Some(v) = read(LOCALE_SDECIMAL) {
                out.decimal = v;
            }
            if let Some(v) = read(LOCALE_STHOUSAND) {
                out.group = v;
            }
            if let Some(v) = read(LOCALE_SSHORTDATE) {
                out.short_date = v.to_lowercase();
            }
        }
        out
    }
}

/// The formats a file refers to by number only.
pub fn builtin(id: u32, locale: &Locale) -> String {
    match id {
        1 => "0",
        2 => "0.00",
        3 => "#,##0",
        4 => "#,##0.00",
        5 | 6 | 37 | 38 => "#,##0;(#,##0)",
        7 | 8 | 39 | 40 => "#,##0.00;(#,##0.00)",
        9 => "0%",
        10 => "0.00%",
        11 => "0.00E+00",
        12 => "# ?/?",
        13 => "# ??/??",
        14 => return locale.short_date.clone(),
        15 => "d-mmm-yy",
        16 => "d-mmm",
        17 => "mmm-yy",
        18 => "h:mm AM/PM",
        19 => "h:mm:ss AM/PM",
        20 => "h:mm",
        21 => "h:mm:ss",
        22 => return format!("{} h:mm", locale.short_date),
        41 | 42 => r#"#,##0;-#,##0;"-""#,
        43 | 44 => r#"#,##0.00;-#,##0.00;"-""#,
        45 => "mm:ss",
        46 => "[h]:mm:ss",
        47 => "mm:ss.0",
        48 => "##0.0E+0",
        _ => "General",
    }
    .to_string()
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Lit(String),
    /// `0`, `#` or `?`.
    Digit(char),
    Dot,
    Comma,
    Percent,
    Exp(bool),
    Date(char, usize),
    Elapsed(char, usize),
    /// `AM/PM` (always uppercase) or the short `A/P` keeping the format's case.
    AmPm(String),
    General,
    Text,
}

#[derive(Default)]
struct Section {
    toks: Vec<Tok>,
    /// Where `toks` holds a `/` that was neither quoted nor escaped.
    slashes: Vec<usize>,
    color: Option<String>,
    condition: Option<(String, f64)>,
    lang: Option<Lang>,
}

fn lang_of(lcid: &str) -> Option<Lang> {
    match u32::from_str_radix(lcid, 16).ok()? & 0x3FF {
        0x21 => Some(Lang::Id),
        0x09 => Some(Lang::En),
        0x0A => Some(Lang::Es),
        0x16 => Some(Lang::PtBr),
        0x01 => Some(Lang::Ar),
        _ => None,
    }
}

fn bracket(body: &str, s: &mut Section) {
    if let Some(money) = body.strip_prefix('$') {
        let (sign, lcid) = money.rsplit_once('-').unwrap_or((money, ""));
        if !sign.is_empty() {
            s.toks.push(Tok::Lit(sign.to_string()));
        }
        s.lang = lang_of(lcid).or(s.lang);
        return;
    }
    let lower = body.to_ascii_lowercase();
    let color = match lower.as_str() {
        "red" => Some("#E5484D".to_string()),
        "blue" => Some("#3E63DD".to_string()),
        "green" => Some("#30A46C".to_string()),
        "magenta" => Some("#FF00FF".to_string()),
        "cyan" => Some("#00FFFF".to_string()),
        "yellow" => Some("#FFFF00".to_string()),
        // Color1 and Color2 stay theme-aware, like Black and White.
        _ => lower
            .strip_prefix("color")
            .and_then(|n| n.parse::<usize>().ok())
            .filter(|n| (3..=56).contains(n))
            .map(|n| {
                let start = (n + 7) * 6;
                format!("#{}", &super::sheet::INDEXED[start..start + 6])
            }),
    };
    if color.is_some() {
        s.color = color;
    }
    let first = lower.chars().next().unwrap_or(' ');
    if matches!(first, 'h' | 'm' | 's') && lower.chars().all(|c| c == first) {
        s.toks.push(Tok::Elapsed(first, lower.len()));
    }
    let digits = lower.trim_start_matches(['<', '>', '=']);
    if digits.len() < lower.len() {
        if let Ok(n) = digits.trim().parse() {
            s.condition = Some((lower[..lower.len() - digits.len()].to_string(), n));
        }
    }
}

fn parse(code: &str) -> Vec<Section> {
    let chars: Vec<char> = code.chars().collect();
    let mut out = vec![Section::default()];
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let rest: String = chars[i..].iter().take(7).collect();
        let s = out.last_mut().expect("never empty");
        i += 1;
        match c {
            ';' => out.push(Section::default()),
            '"' | '[' => {
                let end = if c == '"' { '"' } else { ']' };
                let len = chars[i..].iter().position(|x| *x == end);
                let len = len.unwrap_or(chars.len() - i);
                let body: String = chars[i..i + len].iter().collect();
                i += len + 1;
                if c == '"' {
                    s.toks.push(Tok::Lit(body));
                } else {
                    bracket(&body, s);
                }
            }
            '\\' => {
                if let Some(next) = chars.get(i) {
                    s.toks.push(Tok::Lit(next.to_string()));
                }
                i += 1;
            }
            // "As wide as" and "fill with" the next character.
            '_' | '*' => {
                if c == '_' {
                    s.toks.push(Tok::Lit(" ".into()));
                }
                i += 1;
            }
            '0' | '#' | '?' => s.toks.push(Tok::Digit(c)),
            '.' => s.toks.push(Tok::Dot),
            ',' => s.toks.push(Tok::Comma),
            '%' => s.toks.push(Tok::Percent),
            '@' => s.toks.push(Tok::Text),
            'E' | 'e' if matches!(chars.get(i), Some('+' | '-')) => {
                s.toks.push(Tok::Exp(chars[i] == '+'));
                i += 1;
            }
            'G' | 'g' if rest.eq_ignore_ascii_case("general") => {
                s.toks.push(Tok::General);
                i += 6;
            }
            'A' | 'a' if rest.to_ascii_uppercase().starts_with("AM/PM") => {
                s.toks.push(Tok::AmPm("AM/PM".into()));
                i += 4;
            }
            'A' | 'a' if rest.to_ascii_uppercase().starts_with("A/P") => {
                s.toks.push(Tok::AmPm(chars[i - 1..i + 2].iter().collect()));
                i += 2;
            }
            'y' | 'Y' | 'm' | 'M' | 'd' | 'D' | 'h' | 'H' | 's' | 'S' => {
                let mut n = 1;
                while chars.get(i).is_some_and(|x| x.eq_ignore_ascii_case(&c)) {
                    n += 1;
                    i += 1;
                }
                s.toks.push(Tok::Date(c.to_ascii_lowercase(), n));
            }
            _ => {
                if c == '/' {
                    s.slashes.push(s.toks.len());
                }
                s.toks.push(Tok::Lit(c.to_string()));
            }
        }
    }
    out
}

const EN: &str = "January February March April May June July August September October November December Sunday Monday Tuesday Wednesday Thursday Friday Saturday";
const ID: &str = "Januari Februari Maret April Mei Juni Juli Agustus September Oktober November Desember Minggu Senin Selasa Rabu Kamis Jumat Sabtu";
const ES: &str = "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre domingo lunes martes miércoles jueves viernes sábado";
const PT: &str = "janeiro fevereiro março abril maio junho julho agosto setembro outubro novembro dezembro domingo segunda-feira terça-feira quarta-feira quinta-feira sexta-feira sábado";
const AR: &str = "يناير فبراير مارس أبريل مايو يونيو يوليو أغسطس سبتمبر أكتوبر نوفمبر ديسمبر الأحد الاثنين الثلاثاء الأربعاء الخميس الجمعة السبت";

/// Months from 0, then the days of the week from Sunday at 12.
fn name(lang: Lang, index: usize, short: bool) -> String {
    let names = match lang {
        Lang::Id => ID,
        Lang::En => EN,
        Lang::Es => ES,
        Lang::PtBr => PT,
        Lang::Ar => AR,
    };
    let full = names.split(' ').nth(index).unwrap_or_default();
    match (short && lang != Lang::Ar, full) {
        (true, "Agustus") => "Agu".into(),
        (true, _) => full.chars().take(3).collect(),
        _ => full.into(),
    }
}

/// Days since 1970 to year, month and day.
fn civil(days: i64) -> (i64, usize, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month as usize, doy - (153 * mp + 2) / 5 + 1)
}

fn date(v: f64, s: &Section, locale: &Locale, from_1904: bool) -> Option<String> {
    let v = if from_1904 { v + 1462.0 } else { v };
    if !(0.0..2_958_466.0).contains(&v) {
        return None;
    }
    // Rounded once, to the last decimal shown, so 1.7 s is not 2 s and 7 tenths.
    let places = s.toks.iter().filter(|t| matches!(t, Tok::Digit(_)));
    let places = places.count().min(6) as u32;
    let scale = 10i64.pow(places);
    let ticks = (v * 86_400.0 * scale as f64).round() as i64;
    let (seconds, fraction) = (ticks.div_euclid(scale), ticks.rem_euclid(scale));
    let (serial, time) = (seconds.div_euclid(86_400), seconds.rem_euclid(86_400));
    // Excel believes 1900 was a leap year, so its first two months are one off.
    let days = serial - 25_569 + i64::from(serial < 60);
    let (year, month, day) = civil(days);
    let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
    let lang = s.lang.unwrap_or(locale.lang);
    let has_ampm = s.toks.iter().any(|t| matches!(t, Tok::AmPm(_)));
    let kinds: Vec<(usize, char)> = s
        .toks
        .iter()
        .enumerate()
        .filter_map(|(i, t)| match t {
            Tok::Date(c, _) | Tok::Elapsed(c, _) => Some((i, *c)),
            _ => None,
        })
        .collect();
    let mut out = String::new();
    let mut after_dot = 0;
    for (i, t) in s.toks.iter().enumerate() {
        let pad = |n: i64, len: usize| format!("{n:0len$}", len = len.min(2));
        match t {
            Tok::Lit(l) => out.push_str(l),
            Tok::Dot => out.push_str(if matches!(s.toks.get(i + 1), Some(Tok::Digit(_))) {
                &locale.decimal
            } else {
                "."
            }),
            Tok::Comma => out.push(','),
            Tok::Digit(_) => {
                after_dot += 1;
                let digit = places
                    .checked_sub(after_dot)
                    .map_or(0, |right| fraction / 10i64.pow(right) % 10);
                out.push_str(&digit.to_string());
            }
            Tok::AmPm(form) => {
                let (am, pm) = form.split_once('/').unwrap_or(("AM", "PM"));
                out.push_str(if hour < 12 { am } else { pm });
            }
            Tok::Elapsed(c, n) => {
                let total = match c {
                    'h' => seconds / 3600,
                    'm' => seconds / 60,
                    _ => seconds,
                };
                out.push_str(&format!("{total:0n$}", n = *n));
            }
            Tok::Date('y', n) if *n <= 2 => out.push_str(&format!("{:02}", year % 100)),
            Tok::Date('y', _) => out.push_str(&year.to_string()),
            Tok::Date('d', 3) => {
                out.push_str(&name(lang, 12 + (days + 4).rem_euclid(7) as usize, true))
            }
            Tok::Date('d', n) if *n > 3 => {
                out.push_str(&name(lang, 12 + (days + 4).rem_euclid(7) as usize, false))
            }
            Tok::Date('d', n) => out.push_str(&pad(day, *n)),
            Tok::Date('h', n) if has_ampm => out.push_str(&pad((hour + 11) % 12 + 1, *n)),
            Tok::Date('h', n) => out.push_str(&pad(hour, *n)),
            Tok::Date('s', n) => out.push_str(&pad(second, *n)),
            Tok::Date(_, n) => {
                // `m` is minutes next to hours or seconds, otherwise the month.
                let at = kinds.iter().position(|k| k.0 == i).unwrap_or(0);
                let before = at.checked_sub(1).map(|p| kinds[p].1);
                let minutes = before == Some('h') || kinds.get(at + 1).map(|k| k.1) == Some('s');
                match n {
                    _ if minutes => out.push_str(&pad(minute, *n)),
                    1 | 2 => out.push_str(&pad(month as i64, *n)),
                    3 => out.push_str(&name(lang, month - 1, true)),
                    5 => out.extend(name(lang, month - 1, false).chars().next()),
                    _ => out.push_str(&name(lang, month - 1, false)),
                }
            }
            _ => {}
        }
    }
    Some(out)
}

/// A number with no format of its own: as it is, but without float noise.
pub fn general(v: f64, locale: &Locale) -> String {
    if v == v.trunc() && v.abs() < 1e17 {
        // Adding zero turns "-0" into "0".
        return format!("{:.0}", v + 0.0);
    }
    let size = v.abs();
    let text = if (1e-4..1e17).contains(&size) {
        let whole = size.log10().floor().max(0.0) as usize;
        let s = format!("{v:.*}", 10usize.saturating_sub(whole).max(2));
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        let s = format!("{v:.5E}");
        let (digits, exp) = s.split_once('E').unwrap_or((&s, "0"));
        let digits = digits.trim_end_matches('0').trim_end_matches('.');
        let (sign, exp) = exp.strip_prefix('-').map_or(("+", exp), |e| ("-", e));
        format!("{digits}E{sign}{exp:0>2}")
    };
    text.replace('.', &locale.decimal)
}

fn number(v: f64, s: &Section, locale: &Locale, signed: bool) -> String {
    let toks = &s.toks;
    let is_digit = |t: &Tok| matches!(t, Tok::Digit(_));
    let Some(first) = toks.iter().position(is_digit) else {
        let mut out = String::new();
        for t in toks {
            match t {
                Tok::Lit(l) => out.push_str(l),
                Tok::General | Tok::Text => out.push_str(&general(v.abs(), locale)),
                Tok::Percent => out.push('%'),
                _ => {}
            }
        }
        return if signed && v < 0.0 {
            format!("-{out}")
        } else {
            out
        };
    };
    let exp = toks.iter().position(|t| matches!(t, Tok::Exp(_)));
    let end = exp.unwrap_or(toks.len());
    // An exponent with no digit before it (`E+0`) leaves the number no place.
    if first >= end {
        return general(if signed { v } else { v.abs() }, locale);
    }
    let dot = toks[..end].iter().position(|t| *t == Tok::Dot);
    let int_end = dot.unwrap_or(end);
    let last_int = toks[..int_end].iter().rposition(is_digit).unwrap_or(first);
    let grouped = toks[first.min(last_int)..last_int].contains(&Tok::Comma);
    // Commas after the last digit leave out the thousands.
    let last = toks[..end].iter().rposition(is_digit).unwrap_or(first);
    let after = toks[last + 1..end].iter();
    let thousands = after.take_while(|t| **t == Tok::Comma).count();
    let percent = toks.iter().filter(|t| **t == Tok::Percent).count();
    let mut size = v.abs() * 100f64.powi(percent as i32) / 1000f64.powi(thousands as i32);

    let frac: Vec<char> = toks[int_end..end]
        .iter()
        .filter_map(|t| match t {
            Tok::Digit(c) => Some(*c),
            _ => None,
        })
        .collect();
    let mut power = 0;
    if exp.is_some() && size > 0.0 {
        power = size.log10().floor() as i32;
        size /= 10f64.powi(power);
        if format!("{size:.*}", frac.len()).starts_with("10") {
            size /= 10.0;
            power += 1;
        }
    }
    // Half away from zero like Excel, where 2.675 is meant and 2.67499… is stored.
    // A whole number has nothing to round, and from 16 digits on the nudge would change it.
    let nudged = if size.fract() == 0.0 {
        size
    } else {
        size * (1.0 + f64::EPSILON * 4.0)
    };
    let text = format!("{nudged:.*}", frac.len().min(30));
    let (whole, decimals) = text.split_once('.').unwrap_or((&text, ""));
    let negative = signed && v < 0.0 && text.bytes().any(|b| (b'1'..=b'9').contains(&b));
    let mut digits: Vec<char> = whole.chars().filter(|_| whole != "0").collect();

    // The whole part is filled from the right, the first place takes the rest.
    let mut left: Vec<String> = Vec::new();
    let mut placed = 0;
    for (i, t) in toks[..int_end].iter().enumerate().rev() {
        match t {
            Tok::Digit(c) => loop {
                let digit = digits.pop().or(match c {
                    '0' => Some('0'),
                    '?' => Some('\u{2007}'),
                    _ => None,
                });
                if let Some(d) = digit {
                    if grouped && placed > 0 && placed % 3 == 0 {
                        left.push(locale.group.clone());
                    }
                    left.push(d.to_string());
                    placed += 1;
                }
                if i != first || digits.is_empty() {
                    break;
                }
            },
            Tok::Lit(l) => left.push(l.clone()),
            Tok::Percent => left.push("%".into()),
            _ => {}
        }
    }
    let mut out: String = left.into_iter().rev().collect();
    // With no place before the point (`.00`), the whole part goes right before it.
    out.extend(digits);

    let mut keep = frac.len();
    let decimals: Vec<char> = decimals.chars().collect();
    while keep > 0 && frac[keep - 1] == '#' && decimals.get(keep - 1) == Some(&'0') {
        keep -= 1;
    }
    let mut shown = 0;
    for t in &toks[int_end..] {
        match t {
            Tok::Dot if keep > 0 || frac.is_empty() => out.push_str(&locale.decimal),
            Tok::Digit(_) if shown < frac.len() => {
                if shown < keep {
                    out.push(decimals.get(shown).copied().unwrap_or('0'));
                }
                shown += 1;
            }
            Tok::Exp(plus) => {
                let width = toks[end..].iter().filter(|t| is_digit(t)).count();
                let sign = match (power < 0, plus) {
                    (true, _) => "-",
                    (false, true) => "+",
                    _ => "",
                };
                out.push_str(&format!("E{sign}{:0width$}", power.abs()));
                shown = usize::MAX;
            }
            Tok::Lit(l) => out.push_str(l),
            Tok::Percent => out.push('%'),
            _ => {}
        }
    }
    if negative {
        out.insert(0, '-');
    }
    out
}

/// `x` as a fraction whose denominator is at most `max`. Like Excel, it takes the
/// last step of the continued fraction that fits, which is not always the nearest.
fn nearest_fraction(x: f64, max: f64) -> (f64, f64) {
    let (mut before, mut last) = ((0.0, 1.0), (1.0, 0.0));
    let mut rest = x;
    loop {
        let whole = rest.floor();
        let next = (before.0 + whole * last.0, before.1 + whole * last.1);
        if next.1 > max {
            return last;
        }
        (before, last) = (last, next);
        if rest == whole {
            return last;
        }
        rest = 1.0 / (rest - whole);
    }
}

/// `v` in a format such as `# ?/?` or `# ?/8`, or `None` when it is not one.
fn fraction(v: f64, s: &Section, locale: &Locale, signed: bool) -> Option<String> {
    let toks = &s.toks;
    let [slash] = s.slashes[..] else { return None };
    if toks.iter().any(|t| matches!(t, Tok::Dot | Tok::Exp(_))) {
        return None;
    }
    let is_digit = |t: &Tok| matches!(t, Tok::Digit(_));
    let zeros = |t: &[Tok]| t.iter().filter(|t| **t == Tok::Digit('0')).count();
    // Spaces around the slash are allowed.
    let is_space = |t: &&Tok| matches!(t, Tok::Lit(l) if l == " ");
    let top_end = slash - toks[..slash].iter().rev().take_while(is_space).count();
    let top = top_end
        - toks[..top_end]
            .iter()
            .rev()
            .take_while(|t| is_digit(t))
            .count();
    let bottom = slash + 1 + toks[slash + 1..].iter().take_while(is_space).count();
    // The denominator is either places (`??`) or a number (`8`, `100`).
    let mut fixed = String::new();
    for t in &toks[bottom..] {
        match t {
            Tok::Digit(c) => fixed.push(*c),
            Tok::Lit(l) if l.len() == 1 && l.as_bytes()[0].is_ascii_digit() => fixed.push_str(l),
            _ => break,
        }
    }
    let end = bottom + fixed.len();
    if top == top_end || end == bottom {
        return None;
    }
    let only_places = toks[bottom..end].iter().all(is_digit);
    let fixed: Option<f64> = match only_places {
        true => None,
        false => Some(fixed.parse().ok()?),
    };

    let percents = toks.iter().filter(|t| **t == Tok::Percent).count();
    let size = v.abs() * 100f64.powi(percents as i32);
    // NaN and infinity have no nearest fraction, and a percentage can overflow.
    if !size.is_finite() {
        return None;
    }
    let whole_end = toks[..top].iter().rposition(is_digit).map(|i| i + 1);
    let mut whole = if whole_end.is_some() {
        size.floor()
    } else {
        0.0
    };
    let rest = size - whole;
    let (mut num, den) = match fixed {
        Some(den) => ((rest * den).round(), den),
        None => {
            let places = (end - bottom).min(7) as i32;
            nearest_fraction(rest, 10f64.powi(places) - 1.0)
        }
    };
    if whole_end.is_some() && num >= den {
        whole += 1.0;
        num = 0.0;
    }

    let mut out = String::new();
    let literals = |out: &mut String, range: &[Tok]| {
        for t in range {
            match t {
                Tok::Lit(l) => out.push_str(l),
                Tok::Percent => out.push('%'),
                _ => {}
            }
        }
    };
    // Places without a `0` stay empty for nothing, but a plain 0 is still shown.
    let with_fraction = whole_end.is_none() || num > 0.0 || zeros(&toks[top..top_end]) > 0;
    let mut start = 0;
    if let Some(whole_end) = whole_end {
        let part = &toks[..whole_end];
        if whole > 0.0 || zeros(part) > 0 {
            let part = Section {
                toks: part
                    .iter()
                    .filter(|t| **t != Tok::Percent)
                    .cloned()
                    .collect(),
                ..Section::default()
            };
            out.push_str(&number(whole, &part, locale, false));
            if with_fraction {
                literals(&mut out, &toks[whole_end..top]);
            }
        } else {
            literals(&mut out, part);
            if !with_fraction {
                out.push('0');
            }
        }
        start = top;
    }
    if with_fraction {
        literals(&mut out, &toks[start..top]);
        let (top, bottom) = (zeros(&toks[top..top_end]), zeros(&toks[bottom..end]));
        out.push_str(&format!("{num:0top$}/"));
        match fixed {
            Some(den) => out.push_str(&den.to_string()),
            None => out.push_str(&format!("{den:0bottom$}")),
        }
    }
    literals(&mut out, &toks[end..]);
    if signed && v < 0.0 && (whole > 0.0 || num > 0.0) {
        out.insert(0, '-');
    }
    Some(out)
}

/// What the sheet shows for `v`, and the colour the format asks for.
pub fn format(v: f64, code: &str, locale: &Locale, from_1904: bool) -> (String, Option<String>) {
    let mut sections = parse(code);
    let numeric = sections.len().min(3);
    let fits = |s: &Section| {
        s.condition.as_ref().map(|(op, n)| match op.as_str() {
            "<" => v < *n,
            "<=" => v <= *n,
            ">" => v > *n,
            ">=" => v >= *n,
            "<>" => v != *n,
            _ => v == *n,
        })
    };
    let conditional = sections.iter().any(|s| s.condition.is_some());
    let chosen = if conditional {
        let found = sections[..numeric]
            .iter()
            .position(|s| fits(s) == Some(true));
        found.unwrap_or(numeric - 1)
    } else if v < 0.0 && numeric > 1 {
        1
    } else if v == 0.0 && numeric > 2 {
        2
    } else {
        0
    };
    // A section of its own for negatives writes its own sign, if it wants one.
    // What is left after a condition such as `[>=0]` is one too.
    let takes_positives = |s: &Section| match &s.condition {
        Some((op, n)) => op.starts_with('>') && *n <= 0.0,
        None => false,
    };
    let only_negatives = sections[..chosen].iter().any(takes_positives);
    let signed =
        chosen == 0 || sections[chosen].condition.is_some() || (conditional && !only_negatives);
    let s = sections.swap_remove(chosen);
    let is_date = |t: &Tok| matches!(t, Tok::Date(..) | Tok::Elapsed(..) | Tok::AmPm(_));
    let text = if s.toks.iter().any(is_date) {
        date(v, &s, locale, from_1904).unwrap_or_else(|| general(v, locale))
    } else if s.toks.is_empty() && code.trim().is_empty() {
        general(v, locale)
    } else {
        fraction(v, &s, locale, signed).unwrap_or_else(|| number(v, &s, locale, signed))
    };
    (text.trim().to_string(), s.color)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(v: f64, code: &str) -> String {
        let locale = Locale {
            decimal: ",".into(),
            group: ".".into(),
            short_date: "dd/mm/yyyy".into(),
            lang: Lang::Id,
        };
        format(v, code, &locale, false).0
    }

    #[test]
    fn number_format_colours_follow_the_selected_section() {
        let locale = Locale {
            decimal: ".".into(),
            group: ",".into(),
            short_date: "dd/mm/yyyy".into(),
            lang: Lang::En,
        };
        for (code, expected) in [
            ("[Magenta]0", "#FF00FF"),
            ("[cYaN]0", "#00FFFF"),
            ("[Yellow]0", "#FFFF00"),
            ("[color10]0.0", "#008000"),
            ("[Color46]0", "#FF6600"),
            ("[Color56]0", "#333333"),
            ("[Red]0;[Color10]0", "#E5484D"),
        ] {
            assert_eq!(
                format(1.0, code, &locale, false).1.as_deref(),
                Some(expected),
                "{code}"
            );
        }
        for n in [0, 1, 2, 57, usize::MAX] {
            let code = format!("[Color{n}]0");
            assert_eq!(format(1.0, &code, &locale, false), ("1".into(), None));
        }
    }

    #[test]
    fn long_whole_numbers_keep_every_digit() {
        assert_eq!(show(3374020101010000.0, "0"), "3374020101010000");
        assert_eq!(show(9007199254740991.0, "0"), "9007199254740991");
        assert_eq!(show(-3374020101010000.0, "#,##0"), "-3.374.020.101.010.000");
        assert_eq!(show(3374020101010000.0, "0.00"), "3374020101010000,00");
        // Fractions are still rounded the way they were typed.
        assert_eq!(show(2.675, "0.00"), "2,68");
        assert_eq!(show(1.005, "0.00"), "1,01");
    }

    #[test]
    fn numbers_look_like_they_do_in_the_sheet() {
        let cases = [
            (0.30000000000000004, "General", "0,3"),
            (-5.0, "General", "-5"),
            (0.0, "General", "0"),
            (3374020101010001.0, "General", "3374020101010001"),
            (1234567.0, "General", "1234567"),
            (0.00001234, "General", "1,234E-05"),
            (0.875, "0%", "88%"),
            (0.12345, "0.00%", "12,35%"),
            (1500000.0, "\"Rp\"#,##0", "Rp1.500.000"),
            (-1500000.0, "\"Rp\"#,##0", "-Rp1.500.000"),
            (-1250.5, "#,##0.00;(#,##0.00)", "(1.250,50)"),
            (0.0, "#,##0;-#,##0;\"-\"", "-"),
            (2.675, "0.00", "2,68"),
            (-0.001, "0.00", "0,00"),
            (7.0, "000", "007"),
            (8123456789.0, "0000-0000-0000", "0081-2345-6789"),
            (12345.0, "0.00E+00", "1,23E+04"),
            (12.5, "0.##", "12,5"),
            (1234567.0, "#,##0.0,,\" jt\"", "1,2 jt"),
            (150.0, "[<100]\"kurang\";\"cukup\"", "cukup"),
            (5.0, "[$Rp-421]\\ #,##0", "Rp 5"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }

    #[test]
    fn fractions_are_shown_as_fractions() {
        let cases = [
            (2.5, "# ?/?", "2 1/2"),
            (0.25, "# ??/??", "1/4"),
            (2.5, "# ???/???", "2 1/2"),
            (0.25, "# ?/8", "2/8"),
            (1.75, "?/?", "7/4"),
            // The same fractions as Excel, with no more places than asked for.
            (12.3, "# ?/?", "12 1/3"),
            (12.3, "# ? / ?", "12 1/3"),
            (-123.456, "# ?/?", "-123 1/2"),
            (-1234.5678, "# ??/??", "-1234 46/81"),
            (12345.6789, "# ???/???", "12345 74/109"),
            (0.3, "# ??/??", "3/10"),
            (std::f64::consts::PI, "# ?/?", "3 1/7"),
            (std::f64::consts::PI, "# ??/??", "3 1/7"),
            (std::f64::consts::PI, "# ???/???", "3 16/113"),
            (1.0 / 3.0, "# ?????????/?????????", "1/3"),
            // Nothing left over, or enough for one more.
            (5.0, "# ?/?", "5"),
            (0.0, "# ?/?", "0"),
            (2.99, "# ?/?", "3"),
            (0.99, "# ?/8", "1"),
            (0.001, "# ?/?", "0"),
            (0.0, "?/?", "0/1"),
            (5.0, "# 0/0", "5 0/1"),
            (0.25, "0 ?/?", "0 1/4"),
            (0.25, "# 00/00", "01/04"),
            // A fixed denominator is not reduced.
            (1.5, "# ??/16", "1 8/16"),
            (0.12, "# ??/100", "12/100"),
            (1.5, "?/2", "3/2"),
            // Signs and the text around it.
            (-0.25, "# ?/?", "-1/4"),
            (-2.5, "# ?/?", "-2 1/2"),
            (-0.001, "# ?/?", "0"),
            (-2.5, "# ?/?;(# ?/?)", "(2 1/2)"),
            (1234.5, "#,##0 ?/?", "1.234 1/2"),
            (2.5, "# ?/?\" kg\"", "2 1/2 kg"),
            (2.0, "# ?/?\" kg\"", "2 kg"),
            (0.5, "\"ca. \"# ?/?", "ca. 1/2"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
        for (id, want) in [(12, "2 1/3"), (13, "2 32/99")] {
            let locale = Locale::system();
            let code = builtin(id, &locale);
            assert_eq!(format(2.3232, &code, &locale, false).0, want, "{id}");
        }
    }

    #[test]
    fn values_without_a_fraction_do_not_hang() {
        for (v, code) in [
            (f64::NAN, "# ??/??"),
            (f64::INFINITY, "# ??/??"),
            (f64::NEG_INFINITY, "# ?/8"),
            (1e308, "# ??/??%"),
        ] {
            let (s, locale) = (parse(code), Locale::system());
            assert_eq!(fraction(v, &s[0], &locale, true), None, "{v} as {code}");
            show(v, code);
        }
        // The largest finite value still goes through.
        show(f64::MAX, "# ??/??");
        show(f64::MAX, "??/??");
    }

    #[test]
    fn a_slash_that_is_not_a_fraction_stays_text() {
        let cases = [
            (46377.0, "dd/mm/yyyy", "21/12/2026"),
            (46377.0, "d/m", "21/12"),
            (5.0, "0\"/8\"", "5/8"),
            (5.0, "0\\/0", "0/5"),
            (12.0, "0\" km/h\"", "12 km/h"),
            (12.0, "0/", "12/"),
            (12.0, "/0", "/12"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }

    #[test]
    fn an_exponent_without_digits_before_it_shows_the_plain_number() {
        let cases = [
            (12345.0, "E+0", "12345"),
            (0.5, ".E+0", "0,5"),
            (-5.0, "\"x\"E-00", "-5"),
            (-5.0, "0;E+0", "5"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }

    #[test]
    fn a_format_that_starts_with_the_point_keeps_the_whole_part() {
        let cases = [
            (12.5, ".00", "12,50"),
            (0.5, ".00", ",50"),
            (0.0, ".00", ",00"),
            (-12.5, ".00", "-12,50"),
            (12.5, "$.00", "$12,50"),
            (1.25, ".0%", "125,0%"),
            (12345.0, ".00E+00", "1,23E+04"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }

    #[test]
    fn a_negative_number_that_meets_no_condition_keeps_its_sign() {
        let cases = [
            (-500.0, "[>=1000]#,##0,\"K\";0", "-500"),
            (-1234.0, "[=0]\"-\";#,##0", "-1.234"),
            (500.0, "[>=1000]#,##0,\"K\";0", "500"),
            // Only negatives get here, so the section writes the sign itself.
            (-5.0, "[>=0]0;-0", "-5"),
            (-5.0, "[>=0]0;(0)", "(5)"),
            (-5.0, "0;0", "5"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }

    #[test]
    fn dates_and_times_are_readable() {
        let cases = [
            (46377.0, "dd/mm/yyyy", "21/12/2026"),
            (46377.0, "d mmm yyyy", "21 Des 2026"),
            (
                46377.0,
                "[$-409]dddd, mmmm d, yyyy",
                "Monday, December 21, 2026",
            ),
            (46377.0, "[$-421]dddd", "Senin"),
            (46377.5625, "yyyy-mm-dd h:mm", "2026-12-21 13:30"),
            (0.5625, "h:mm AM/PM", "1:30 PM"),
            (0.1875, "hh:mm", "04:30"),
            (1.5, "[h]:mm", "36:00"),
            (0.5, "mm:ss", "00:00"),
            (83.2 / 86_400.0, "mm:ss.0", "01:23,2"),
            (83.7 / 86_400.0, "mm:ss.0", "01:23,7"),
            (83.75 / 86_400.0, "mm:ss.00", "01:23,75"),
            (59.96 / 86_400.0, "mm:ss.0", "01:00,0"),
            (83.7 / 86_400.0, "mm:ss", "01:24"),
            (1.0, "dd/mm/yyyy", "01/01/1900"),
            (61.0, "dd/mm/yyyy", "01/03/1900"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
        let locale = Locale::system();
        assert_eq!(format(0.0, "yyyy-mm-dd", &locale, true).0, "1904-01-01");
        assert!(!locale.decimal.is_empty());
    }

    #[test]
    fn am_pm_keeps_the_short_form_and_case_from_the_format() {
        let cases = [
            (0.378472222, "h:mm A/P", "9:05 A"),
            (0.878472222, "h:mm A/P", "9:05 P"),
            (0.878472222, "h:mm a/p", "9:05 p"),
            (0.878472222, "h:mm AM/PM", "9:05 PM"),
            (0.378472222, "h:mm AM/PM", "9:05 AM"),
            (0.878472222, "h:mm am/pm", "9:05 PM"),
            (0.378472222, "h:mm am/pm", "9:05 AM"),
        ];
        for (v, code, want) in cases {
            assert_eq!(show(v, code), want, "{v} as {code}");
        }
    }
}
