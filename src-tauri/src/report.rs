//! Bug reports. Builds a text the person reads, copies and pastes themselves:
//! the facts a maintainer asks first (version, system, engine, mode) and the
//! end of the diagnostic log with personal details hidden. Nothing is sent
//! from here; the page only opens GitHub's issue form in the browser.
//!
//! The log already avoids message text (see dlog.rs), but system error strings
//! can carry a profile path, and the page can write `js:` lines, so [`redact`]
//! hides the home folder, the user name, addresses and phone numbers before
//! anything leaves the app.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Log lines kept in a report: enough to show what led up to a failure.
pub const TAIL_LINES: usize = 200;

/// The panic line from the previous run, read once at startup.
static CRASH: OnceLock<Option<String>> = OnceLock::new();
/// Set when the person answers the crash prompt with "report": the settings
/// page opens on the report section once.
static FOCUS: AtomicBool = AtomicBool::new(false);

/// Hide personal details in log text. `home` is the profile folder and `user`
/// the account name; both are matched without regard to case, as Windows
/// paths are. Error codes and timestamps stay readable.
pub fn redact(text: &str, home: Option<&str>, user: Option<&str>) -> String {
    let mut out = text.to_string();
    if let Some(home) = home.map(|h| h.trim_end_matches(['\\', '/'])) {
        if home.len() >= 3 {
            for form in [
                home.to_string(),
                home.replace('\\', "/"),
                home.replace('\\', "\\\\"),
            ] {
                out = replace_ci(&out, &form, "~", false);
            }
        }
    }
    if let Some(user) = user.filter(|u| u.chars().count() >= 3) {
        out = replace_ci(&out, user, "<user>", true);
    }
    let out = hide_addresses(&out);
    hide_numbers(&out)
}

/// ASCII case-insensitive replace. With `whole`, only where the match is not
/// part of a longer word, so a user called "Ana" leaves "Analytics" alone.
fn replace_ci(hay: &str, needle: &str, with: &str, whole: bool) -> String {
    let (h, n) = (hay.to_ascii_lowercase(), needle.to_ascii_lowercase());
    if n.is_empty() {
        return hay.to_string();
    }
    let word = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    let mut out = String::with_capacity(hay.len());
    let mut at = 0;
    while let Some(i) = h[at..].find(&n) {
        let start = at + i;
        let end = start + n.len();
        let bounded =
            !whole || (!word(hay[..start].chars().last()) && !word(hay[end..].chars().next()));
        out.push_str(&hay[at..start]);
        out.push_str(if bounded { with } else { &hay[start..end] });
        at = end;
    }
    out.push_str(&hay[at..]);
    out
}

/// `name@host` in any form: email addresses and WhatsApp ids
/// (`628123…@c.us`, `…@lid`).
fn hide_addresses(text: &str) -> String {
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    let host = |c: char| c.is_alphanumeric() || ".-".contains(c);
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '@' {
            let mut s = out.len();
            let tail: Vec<char> = out.chars().rev().take_while(|c| local(*c)).collect();
            s -= tail.iter().map(|c| c.len_utf8()).sum::<usize>();
            let mut e = i + 1;
            while e < chars.len() && host(chars[e]) {
                e += 1;
            }
            if !tail.is_empty() && e > i + 1 {
                out.truncate(s);
                out.push_str("<address>");
                i = e;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// Phone numbers: `+` and 8 or more digits (spaces and dashes allowed), a run
/// of 10–15 digits starting with 0, or of 11–15 digits not starting with 1.
/// Unix seconds (10 digits), milliseconds (13 digits starting with 1) and
/// Windows error codes stay.
fn hide_numbers(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < chars.len() {
        let after_word = i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_');
        if chars[i] == '+' && !after_word {
            let (mut e, mut digits) = (i + 1, 0);
            while e < chars.len() && (chars[e].is_ascii_digit() || " -".contains(chars[e])) {
                digits += chars[e].is_ascii_digit() as usize;
                e += 1;
            }
            while e > i + 1 && !chars[e - 1].is_ascii_digit() {
                e -= 1;
            }
            if digits >= 8 {
                out.push_str("<phone>");
                i = e;
                continue;
            }
        }
        if chars[i].is_ascii_digit() && !after_word {
            let mut e = i;
            while e < chars.len() && chars[e].is_ascii_digit() {
                e += 1;
            }
            let n = e - i;
            let glued = e < chars.len() && (chars[e].is_alphabetic() || chars[e] == '_');
            let phone = match chars[i] {
                '0' => (10..=15).contains(&n),
                '1' => false,
                _ => (11..=15).contains(&n),
            };
            if phone && !glued {
                out.push_str("<phone>");
            } else {
                out.extend(&chars[i..e]);
            }
            i = e;
            continue;
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

/// The last `n` lines of a log.
pub fn tail(log: &str, n: usize) -> String {
    let lines: Vec<&str> = log.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The panic line of a run's log, if it ended in one. Only lines written by
/// the panic hook count: `[ts] PANIC: …`. Page lines start with `js:`.
pub fn crash_line(log: &str) -> Option<String> {
    log.lines()
        .rev()
        .find(|l| {
            l.strip_prefix('[')
                .and_then(|r| r.split_once("] "))
                .is_some_and(|(ts, msg)| {
                    ts.chars().all(|c| c.is_ascii_digit())
                        && msg.starts_with(crate::dlog::PANIC_MARK)
                })
        })
        .map(str::to_string)
}

/// What a maintainer asks first.
pub struct Facts {
    pub version: String,
    pub install: String,
    pub system: String,
    pub webview: String,
    pub accounts: usize,
    pub mode: String,
    pub language: String,
}

impl Facts {
    /// One line for the issue form's "System" field.
    pub fn system_line(&self) -> String {
        format!("{} · {} · {}", self.system, self.webview, self.install)
    }
}

/// The report as Markdown: facts, the crash if there was one, then the log.
pub fn compose(f: &Facts, crash: Option<&str>, log: &str) -> String {
    let mut s = format!(
        "**Zeph** {} ({})\n**System** {}\n**Engine** {}\n**Accounts** {} · mode {} · language {}\n",
        f.version, f.install, f.system, f.webview, f.accounts, f.mode, f.language
    );
    if let Some(c) = crash {
        s.push_str(&format!("**Previous run ended with**\n```\n{c}\n```\n"));
    }
    let which = if crash.is_some() {
        "previous run"
    } else {
        "this run"
    };
    s.push_str(&format!(
        "\n<details><summary>Log ({which}, last {TAIL_LINES} lines, personal details hidden)</summary>\n\n```\n{}\n```\n</details>\n",
        log.trim_end()
    ));
    s
}

/// Percent-encode a query value.
pub fn encode(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for b in v.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// GitHub's new-issue form with the bug template and its fields filled in.
pub fn issue_url(repo: &str, f: &Facts) -> String {
    format!(
        "https://github.com/{repo}/issues/new?template=bug.yml&version={}&system={}",
        encode(&format!("{} ({})", f.version, f.install)),
        encode(&f.system_line())
    )
}

/// The system as people know it: "Windows 11 (build 26100.2605)",
/// a Linux distribution's name and desktop, or "macOS".
pub fn system_name() -> String {
    let arch = std::env::consts::ARCH;
    #[cfg(windows)]
    let name = windows_name();
    #[cfg(target_os = "linux")]
    let name = linux_name();
    #[cfg(target_os = "macos")]
    let name = String::from("macOS");
    format!("{name} {arch}")
}

#[cfg(windows)]
fn windows_name() -> String {
    use windows::core::w;
    use windows::Win32::System::Registry::{
        RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    };
    let key = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    let mut buf = [0u16; 32];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: the buffer and its byte length match; the value is a short string.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("CurrentBuild"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len as *mut u32),
        )
    };
    let build = if read.is_ok() {
        String::from_utf16_lossy(&buf[..(len as usize / 2).saturating_sub(1)])
    } else {
        String::new()
    };
    let mut ubr = 0u32;
    let mut size = 4u32;
    // SAFETY: a DWORD read into a u32 of the stated size.
    let has_ubr = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("UBR"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut ubr as *mut u32).cast()),
            Some(&mut size as *mut u32),
        )
    }
    .is_ok();
    let major = if build.parse::<u32>().is_ok_and(|b| b >= 22000) {
        "11"
    } else {
        "10"
    };
    match (build.is_empty(), has_ubr) {
        (true, _) => "Windows".into(),
        (false, true) => format!("Windows {major} (build {build}.{ubr})"),
        (false, false) => format!("Windows {major} (build {build})"),
    }
}

#[cfg(target_os = "linux")]
fn linux_name() -> String {
    let distro = std::fs::read_to_string("/etc/os-release")
        .ok()
        .and_then(|s| {
            s.lines().find_map(|l| {
                l.strip_prefix("PRETTY_NAME=")
                    .map(|v| v.trim_matches('"').to_string())
            })
        })
        .unwrap_or_else(|| "Linux".into());
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    match (desktop.is_empty(), session.is_empty()) {
        (true, true) => distro,
        _ => format!("{distro} ({desktop} {session})")
            .replace("( ", "(")
            .replace(" )", ")"),
    }
}

/// Read the previous run's log once, at startup, for a panic line.
pub fn check_previous_run() -> Option<String> {
    CRASH
        .get_or_init(|| {
            let (_, previous) = crate::dlog::paths()?;
            crash_line(&std::fs::read_to_string(previous).ok()?)
        })
        .clone()
}

pub fn request_focus() {
    FOCUS.store(true, Ordering::SeqCst);
}

/// Whether the settings page should open on the report section (once).
pub fn take_focus() -> bool {
    FOCUS.swap(false, Ordering::SeqCst)
}

/// The profile folder and user name, for [`redact`].
pub fn identity() -> (Option<String>, Option<String>) {
    #[cfg(windows)]
    let (home, user) = ("USERPROFILE", "USERNAME");
    #[cfg(not(windows))]
    let (home, user) = ("HOME", "USER");
    (std::env::var(home).ok(), std::env::var(user).ok())
}

/// The facts for this install, gathered when a report is made.
pub fn facts(app: &tauri::AppHandle) -> Facts {
    let accounts = crate::accounts::load(app);
    let webview = tauri::webview_version().unwrap_or_else(|_| "unknown".into());
    #[cfg(windows)]
    let engine = "WebView2";
    #[cfg(target_os = "linux")]
    let engine = "WebKitGTK";
    #[cfg(target_os = "macos")]
    let engine = "WKWebView";
    Facts {
        version: app.package_info().version.to_string(),
        install: crate::update_service::method().id().to_string(),
        system: system_name(),
        webview: format!("{engine} {webview}"),
        accounts: accounts.accounts.len(),
        mode: format!("{:?}", accounts.mode),
        language: crate::i18n::current().code().to_string(),
    }
}

/// The report text: from the previous run's log after a crash, else this run's.
pub fn build(app: &tauri::AppHandle) -> String {
    let crash = check_previous_run();
    let (home, user) = identity();
    let hide = |t: &str| redact(t, home.as_deref(), user.as_deref());
    let log = crate::dlog::paths()
        .map(|(now, previous)| if crash.is_some() { previous } else { now })
        .and_then(|p| std::fs::read_to_string(p).ok())
        .unwrap_or_default();
    compose(
        &facts(app),
        crash.as_deref().map(hide).as_deref(),
        &hide(&tail(&log, TAIL_LINES)),
    )
}

/// After a crash, offer the report once the app is up. The answer only opens
/// Settings on the report section; nothing is sent.
pub fn offer_after_crash(app: &tauri::AppHandle) {
    use crate::i18n::tr;
    use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
    if check_previous_run().is_none() {
        return;
    }
    crate::dlog::log("report: previous run ended in a panic");
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(4));
        let open = app
            .dialog()
            .message(tr("Na última vez, o Zeph parou por causa de um erro. Quer abrir o relatório para enviá-lo? Nada é enviado sem você."))
            .title(tr("O Zeph fechou inesperadamente"))
            .kind(MessageDialogKind::Warning)
            .buttons(MessageDialogButtons::OkCancelCustom(
                tr("Abrir relatório").into_owned(),
                tr("Agora não").into_owned(),
            ))
            .blocking_show();
        if open {
            request_focus();
            crate::window::open_settings_window(&app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_the_profile_folder_in_every_spelling() {
        let log = r"open C:\Users\Chin\Downloads\a.pdf; c:/users/chin/x; C:\\Users\\Chin\\y";
        let r = redact(log, Some(r"C:\Users\Chin"), None);
        assert_eq!(r, r"open ~\Downloads\a.pdf; ~/x; ~\\y");
    }

    #[test]
    fn hides_the_user_name_only_as_a_whole_word() {
        let r = redact("D:\\Ana\\file and Analytics, ana.", None, Some("Ana"));
        assert_eq!(r, "D:\\<user>\\file and Analytics, <user>.");
    }

    #[test]
    fn ignores_names_too_short_to_be_safe() {
        assert_eq!(redact("Al went to A1", None, Some("Al")), "Al went to A1");
    }

    #[test]
    fn hides_emails_and_whatsapp_ids() {
        let r = redact(
            "from me.x+1@mail.co.id to 6281234567890@c.us and 123@lid",
            None,
            None,
        );
        assert_eq!(r, "from <address> to <address> and <address>");
    }

    #[test]
    fn hides_phone_numbers() {
        let r = redact(
            "call +62 812-3456-7890, 081234567890 or 6281234567890.",
            None,
            None,
        );
        assert_eq!(r, "call <phone>, <phone> or <phone>.");
    }

    #[test]
    fn keeps_timestamps_and_error_codes() {
        let line = "[1766282997] toast failed: 0x80070005 (-2147024891) at 1766282997123 id42";
        assert_eq!(redact(line, None, None), line);
    }

    #[test]
    fn keeps_a_bare_plus_and_short_numbers() {
        let line = "Ctrl+Shift+P, 3+4, +123";
        assert_eq!(redact(line, None, None), line);
    }

    #[test]
    fn tail_keeps_the_last_lines() {
        assert_eq!(tail("a\nb\nc\n", 2), "b\nc");
        assert_eq!(tail("a", 5), "a");
    }

    #[test]
    fn a_crash_is_a_panic_hook_line_only() {
        let log = "[1] start\n[2] PANIC: panicked at src/x.rs:1:1:\n[3] js: PANIC: fake";
        assert_eq!(
            crash_line(log).as_deref(),
            Some("[2] PANIC: panicked at src/x.rs:1:1:")
        );
        assert_eq!(crash_line("[1] js: PANIC: fake\n[2] ok"), None);
        assert_eq!(crash_line("[x] PANIC: no"), None);
    }

    fn facts() -> Facts {
        Facts {
            version: "1.0.0".into(),
            install: "nsis".into(),
            system: "Windows 11 (build 26100.1) x86_64".into(),
            webview: "WebView2 143.0".into(),
            accounts: 2,
            mode: "Work".into(),
            language: "en".into(),
        }
    }

    #[test]
    fn report_names_the_run_its_log_comes_from() {
        let ok = compose(&facts(), None, "[1] a\n");
        assert!(ok.contains("**Zeph** 1.0.0 (nsis)") && ok.contains("this run"));
        assert!(!ok.contains("Previous run ended"));
        let crashed = compose(&facts(), Some("[2] PANIC: boom"), "[1] a");
        assert!(crashed.contains("[2] PANIC: boom") && crashed.contains("previous run"));
    }

    #[test]
    fn issue_url_fills_the_template_fields() {
        let u = issue_url("o/r", &facts());
        assert!(u.starts_with("https://github.com/o/r/issues/new?template=bug.yml&version=1.0.0%20%28nsis%29&system=Windows%2011"));
        assert!(!u.contains(' '));
    }
}
