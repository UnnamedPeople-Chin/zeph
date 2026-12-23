use std::sync::atomic::{AtomicBool, Ordering};

/// Settings → "Show unread counts" (issue #100). Display code goes through
/// [`visible`], so with the setting off no count reaches the tray, the dock or
/// taskbar badge, the window title or the app's own account lists. The counts
/// themselves are still tracked; notifications do not depend on this flag.
static SHOW: AtomicBool = AtomicBool::new(true);

/// Store the setting. Returns true when the value changed.
pub fn set_show(show: bool) -> bool {
    SHOW.swap(show, Ordering::Relaxed) != show
}

/// The count to display for `count` unread chats: zero while counts are hidden.
pub fn visible(count: u32) -> u32 {
    if SHOW.load(Ordering::Relaxed) {
        count
    } else {
        0
    }
}

/// The value of an ASCII, Arabic-Indic or Extended Arabic-Indic (Persian, Urdu) digit.
fn digit_value(c: char) -> Option<u32> {
    match c {
        '0'..='9' => Some(c as u32 - '0' as u32),
        '\u{0660}'..='\u{0669}' => Some(c as u32 - 0x0660),
        '\u{06f0}'..='\u{06f9}' => Some(c as u32 - 0x06f0),
        _ => None,
    }
}

/// Parse the unread count from a WhatsApp Web document title like "(3) WhatsApp".
/// Returns 0 when there is no leading "(n)" group.
pub fn parse_unread(title: &str) -> u32 {
    // Right-to-left locales can put invisible direction marks before the "(".
    let t = title.trim_start_matches(|c: char| {
        c.is_whitespace()
            || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    });
    let Some(rest) = t.strip_prefix('(') else {
        return 0;
    };
    // "1,234", "1.234" or Arabic "1\u{066c}234" style grouping: skip separators between digits.
    let mut digits = String::new();
    let mut chars = rest.chars().peekable();
    while let Some(c) = chars.next() {
        if let Some(d) = digit_value(c) {
            digits.push_str(&d.to_string());
        } else if matches!(c, ',' | '.' | '\u{202f}' | '\u{a0}' | '\u{066c}')
            && !digits.is_empty()
            && chars.peek().is_some_and(|n| digit_value(*n).is_some())
        {
            continue;
        } else {
            break;
        }
    }
    digits.parse().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::{parse_unread, set_show, visible};

    #[test]
    fn hidden_counts_display_as_zero() {
        // One test owns the global flag, so parallel tests cannot race on it.
        set_show(false);
        assert_eq!(visible(7), 0);
        assert!(set_show(true), "turning it back on is a change");
        assert_eq!(visible(7), 7);
        assert!(!set_show(true), "no change the second time");
    }

    #[test]
    fn no_parentheses_is_zero() {
        assert_eq!(parse_unread("WhatsApp"), 0);
    }

    #[test]
    fn simple_count() {
        assert_eq!(parse_unread("(3) WhatsApp"), 3);
    }

    #[test]
    fn leading_whitespace_ok() {
        assert_eq!(parse_unread("  (12) WhatsApp"), 12);
    }

    #[test]
    fn plus_suffix_takes_digits() {
        assert_eq!(parse_unread("(99+) WhatsApp"), 99);
    }

    #[test]
    fn zero_count() {
        assert_eq!(parse_unread("(0) WhatsApp"), 0);
    }

    #[test]
    fn direction_marks_before_the_count_are_ignored() {
        assert_eq!(parse_unread("\u{200e}(4) WhatsApp"), 4);
        assert_eq!(parse_unread("\u{200f} \u{202b}(2) WhatsApp"), 2);
    }

    #[test]
    fn grouped_thousands_are_one_number() {
        assert_eq!(parse_unread("(1,234) WhatsApp"), 1234);
        assert_eq!(parse_unread("(1.234) WhatsApp"), 1234);
        assert_eq!(parse_unread("(5, x) WhatsApp"), 5);
    }

    #[test]
    fn arabic_indic_digits_are_read() {
        // Escapes, because right-to-left text reorders the line in an editor.
        assert_eq!(parse_unread("(\u{0663}) WhatsApp"), 3);
        assert_eq!(parse_unread("(\u{0669}\u{0669}+) WhatsApp"), 99);
        // The first and last digit of each range: Arabic, then Persian and Urdu.
        assert_eq!(parse_unread("(\u{0661}\u{0660}\u{0669}) WhatsApp"), 109);
        assert_eq!(parse_unread("(\u{06f1}\u{06f0}\u{06f9}) WhatsApp"), 109);
        // Grouped thousands with the Arabic separator.
        assert_eq!(
            parse_unread("(\u{0661}\u{066c}\u{0662}\u{0663}\u{0664}) WhatsApp"),
            1234
        );
        assert_eq!(parse_unread("(\u{0665}\u{066c} x) WhatsApp"), 5);
        // Direction marks before the count.
        assert_eq!(
            parse_unread("\u{200f}\u{202b}(\u{0661}\u{0662}) WhatsApp"),
            12
        );
    }

    #[test]
    fn cleared_title_is_zero() {
        assert_eq!(parse_unread("WhatsApp"), 0);
        assert_eq!(parse_unread("\u{200e}WhatsApp"), 0);
    }

    #[test]
    fn malformed_is_zero() {
        assert_eq!(parse_unread("(abc) WhatsApp"), 0);
        assert_eq!(parse_unread(""), 0);
        assert_eq!(parse_unread("()"), 0);
    }
}
