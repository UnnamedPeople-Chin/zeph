//! Windows-only: register the app's AppUserModelID (AUMID) at runtime so WinRT
//! toast notifications actually render for the installed app (issue #3).
//!
//! Every toast `notify.rs` raises carries the bundle identifier
//! (`com.jizdanyr.zeph`) as its `System.AppUserModel.ID`.
//! Windows only renders a toast whose AUMID is *registered* on the system. The
//! NSIS/MSI installers do tag their Start-Menu shortcut with the AUMID, but
//! that registration is fragile: the Desktop shortcut carries no AUMID, a
//! per-user vs per-machine path mismatch or a regenerated shortcut can drop the
//! property, and a raw-exe run has none at all. When the AUMID is unregistered
//! the WinRT call fails *silently*, so no notification ever appears.
//!
//! Registering the AUMID under HKCU on every launch makes toast delivery
//! self-sufficient regardless of installer or launch path. Both steps below are
//! per-user (no admin), idempotent, and best-effort: a failure only means
//! toasts may not render, so we log and never panic or block startup.
//!
//! The AUMID is read from the live Tauri config `identifier`, i.e. the exact
//! value `notify.rs` passes to `Toast::new`, so the two can never drift apart.

use tauri::AppHandle;
#[cfg(windows)]
use tauri::Manager;

/// No-op on every platform except Windows.
#[allow(unused_variables)]
pub fn register(app: &AppHandle) {
    #[cfg(windows)]
    {
        let config = app.config();
        let aumid = &config.identifier;
        let display = config.product_name.as_deref().unwrap_or("Zeph");
        let icon = logo_file(app, &crate::settings::load(app));
        win::register(aumid, display, icon.as_deref());
    }
}

/// Open `whatsapp://` links in Zeph when nothing else does. Only the installer
/// used to register them, so uninstalling another app that shared the scheme
/// left the links dead. A handler that still works is never replaced.
pub fn register_links() {
    #[cfg(all(windows, not(debug_assertions)))]
    match std::env::current_exe().map(|exe| win::register_scheme("whatsapp", &exe)) {
        Ok(Ok(true)) => crate::dlog::log("links: whatsapp:// had no handler, registered"),
        Ok(Ok(false)) => {}
        Ok(Err(e)) => crate::dlog::log(&format!("links: registration failed: {e:?}")),
        Err(e) => crate::dlog::log(&format!("links: own path unknown: {e}")),
    }
}

/// Point the registration at the logo now chosen in Settings → Look.
#[cfg(windows)]
pub fn refresh_logo(app: &AppHandle, s: &crate::settings::Settings) {
    let config = app.config();
    let display = config.product_name.as_deref().unwrap_or("Zeph");
    let icon = logo_file(app, s);
    if let Err(e) = win::write_registry(&config.identifier, display, icon.as_deref()) {
        crate::dlog::log(&format!("aumid: could not update the logo: {e:?}"));
    }
}

/// One file per colour, so Windows never shows a cached one under the same name.
#[cfg(windows)]
fn logo_file(app: &AppHandle, s: &crate::settings::Settings) -> Option<std::path::PathBuf> {
    let dir = app.path().app_local_data_dir().ok()?;
    let name = format!("notification-logo-{}.png", crate::look::logo_accent(s));
    write_icon(&dir.join(name), crate::look::toast_png(s))
}

/// The logo Windows shows in the toast header (issue #40). The registry's
/// `IconUri` must name an image file, so the bundled PNG is written next to the
/// app's data; it is rewritten only when its bytes differ.
#[cfg(windows)]
fn write_icon(path: &std::path::Path, icon: &[u8]) -> Option<std::path::PathBuf> {
    if std::fs::read(path).ok().as_deref() != Some(icon) {
        let dir = path.parent()?;
        let written = std::fs::create_dir_all(dir).and_then(|()| std::fs::write(path, icon));
        if let Err(e) = written {
            crate::dlog::log(&format!("aumid: could not write the toast logo: {e}"));
            return None;
        }
    }
    Some(path.to_path_buf())
}

#[cfg(windows)]
mod win {
    use std::path::Path;
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW, HKEY, HKEY_CLASSES_ROOT,
        HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;

    /// UTF-16, NUL-terminated — suitable for `PCWSTR` args and `REG_SZ` data.
    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn register(aumid: &str, display_name: &str, icon: Option<&Path>) {
        // Step 1 — the registry entry is what makes the Action Center render
        // the toast for an unpackaged desktop app.
        match write_registry(aumid, display_name, icon) {
            Ok(()) => crate::dlog::log(&format!(
                "aumid: HKCU\\Software\\Classes\\AppUserModelId\\{aumid} registered"
            )),
            Err(e) => crate::dlog::log(&format!("aumid: registry registration FAILED: {e:?}")),
        }
        // Step 2 — pin this process to the AUMID (taskbar grouping + toast
        // attribution). Harmless if it fails; we just log.
        let id = wide(aumid);
        match unsafe { SetCurrentProcessExplicitAppUserModelID(PCWSTR(id.as_ptr())) } {
            Ok(()) => crate::dlog::log(&format!(
                "aumid: SetCurrentProcessExplicitAppUserModelID({aumid}) ok"
            )),
            Err(e) => crate::dlog::log(&format!(
                "aumid: SetCurrentProcessExplicitAppUserModelID FAILED: {e:?}"
            )),
        }
    }

    /// Writes `HKCU\Software\Classes\AppUserModelId\<AUMID>` with a `DisplayName`
    /// and, when the logo was written, an `IconUri` (both REG_SZ). Idempotent —
    /// overwritten on every launch, which also self-heals a Start-Menu shortcut
    /// that lost its AUMID property.
    pub fn write_registry(
        aumid: &str,
        display_name: &str,
        icon: Option<&Path>,
    ) -> windows::core::Result<()> {
        let subkey = wide(&format!("Software\\Classes\\AppUserModelId\\{aumid}"));
        let mut hkey = HKEY(std::ptr::null_mut());
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
            .ok()?;
        }

        let mut set = set_sz(hkey, "DisplayName", display_name);
        if let (Ok(()), Some(icon)) = (&set, icon) {
            set = set_sz(hkey, "IconUri", &icon.to_string_lossy());
        }
        // Always close the key, then surface any set error.
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        set
    }

    /// Registers `exe` for `scheme` under HKCU, in the installer's own format so
    /// its uninstaller recognises the entry. False when a handler is in place.
    #[cfg_attr(debug_assertions, allow(dead_code))]
    pub fn register_scheme(scheme: &str, exe: &Path) -> windows::core::Result<bool> {
        if handler(scheme).is_some_and(|command| works(&command)) {
            return Ok(false);
        }
        let exe = exe.to_string_lossy();
        let base = format!("Software\\Classes\\{scheme}");
        set_default(&format!("{base}\\DefaultIcon"), &format!("\"{exe}\",0"))?;
        let command = format!("\"{exe}\" \"%1\"");
        set_default(&format!("{base}\\shell\\open\\command"), &command)?;
        set_values(&base, &[("URL Protocol", ""), ("", "URL:WhatsApp link")])?;
        Ok(true)
    }

    fn set_default(subkey: &str, value: &str) -> windows::core::Result<()> {
        set_values(subkey, &[("", value)])
    }

    fn set_values(subkey: &str, values: &[(&str, &str)]) -> windows::core::Result<()> {
        let subkey = wide(subkey);
        let mut hkey = HKEY(std::ptr::null_mut());
        unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey.as_ptr()),
                None,
                PCWSTR::null(),
                REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut hkey,
                None,
            )
            .ok()?;
        }
        let set = values.iter().try_for_each(|(n, v)| set_sz(hkey, n, v));
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        set
    }

    /// The command Windows runs for `scheme`, per user or for the whole PC.
    fn handler(scheme: &str) -> Option<String> {
        let subkey = wide(&format!("{scheme}\\shell\\open\\command"));
        let mut buf = [0u16; 2048];
        let mut size = std::mem::size_of_val(&buf) as u32;
        let read = unsafe {
            RegGetValueW(
                HKEY_CLASSES_ROOT,
                PCWSTR(subkey.as_ptr()),
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        // A command too long for the buffer is still somebody's handler.
        if read == windows::Win32::Foundation::ERROR_MORE_DATA {
            return Some("?".into());
        }
        read.ok().ok()?;
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.trim().is_empty())
    }

    /// Whether the program a command names is still there. When the path cannot
    /// be told for sure, the handler is left alone.
    fn works(command: &str) -> bool {
        let command = command.trim();
        let path = match command.strip_prefix('"') {
            Some(rest) => rest.split('"').next().unwrap_or(rest),
            None => match command.to_ascii_lowercase().find(".exe") {
                Some(end) => &command[..end + 4],
                None => return true,
            },
        };
        let path = Path::new(path);
        !path.is_absolute() || path.exists()
    }

    /// One REG_SZ value; its data is the NUL-terminated UTF-16 bytes of `value`.
    fn set_sz(hkey: HKEY, name: &str, value: &str) -> windows::core::Result<()> {
        let name = wide(name);
        let data = wide(value);
        let bytes = unsafe {
            std::slice::from_raw_parts(data.as_ptr() as *const u8, std::mem::size_of_val(&data[..]))
        };
        unsafe { RegSetValueExW(hkey, PCWSTR(name.as_ptr()), None, REG_SZ, Some(bytes)) }.ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use windows::Win32::System::Registry::RegDeleteTreeW;

        #[test]
        fn a_dead_link_handler_is_replaced_and_a_working_one_is_kept() {
            let scheme = format!("zeph-test-{}", std::process::id());
            let base = format!("Software\\Classes\\{scheme}");
            let exe = std::env::current_exe().unwrap();
            let ours = format!("\"{}\" \"%1\"", exe.display());
            // What another app's uninstaller leaves: the key without a command.
            set_values(&base, &[("URL Protocol", "")]).unwrap();
            let empty = (register_scheme(&scheme, &exe), handler(&scheme));
            let other = Path::new("C:\\Other App\\other.exe");
            let kept = (register_scheme(&scheme, other), handler(&scheme));
            // Its program is gone.
            let command = format!("{base}\\shell\\open\\command");
            set_default(&command, "\"C:\\No Such App\\gone.exe\" \"%1\"").unwrap();
            let gone = (register_scheme(&scheme, &exe), handler(&scheme));
            let key = wide(&base);
            let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(key.as_ptr())) };
            assert_eq!(empty, (Ok(true), Some(ours.clone())));
            assert_eq!(kept, (Ok(false), Some(ours.clone())));
            assert_eq!(gone, (Ok(true), Some(ours)));
        }

        #[test]
        fn a_handler_with_an_unclear_path_is_left_alone() {
            assert!(works("rundll32 something %1"));
            assert!(works("other.exe %1"));
            assert!(!works("C:\\No Such App\\gone.EXE %1"));
        }
    }
}
