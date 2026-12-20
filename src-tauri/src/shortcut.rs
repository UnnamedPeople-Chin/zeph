//! Windows: the taskbar button of a pinned app shows its *shortcut's* icon, not
//! the window's, so Zeph's own shortcuts (taskbar pin, desktop, Start menu)
//! follow the logo chosen in Settings → Look too. The original logo is the exe's
//! own icon; any other is an .ico written next to the app's data.
//!
//! Only shortcuts that start this very exe are touched, and only while their icon
//! is one of ours, so an icon the user gave a shortcut stays.

use crate::appicon::AppIcon;
use tauri::image::Image;

/// What Windows shows somewhere at 100, 125, 150 and 200 % scaling.
const SIZES: [u32; 14] = [16, 20, 24, 30, 32, 36, 40, 48, 60, 64, 72, 96, 128, 256];

/// An .ico with every size in `SIZES` the artwork is large enough for.
#[cfg_attr(not(windows), allow(dead_code))]
fn ico(icon: &AppIcon) -> Vec<u8> {
    let frames: Vec<Image> = SIZES
        .iter()
        .map(|&size| (if size <= 32 { &icon.small } else { &icon.big }, size))
        .filter(|(art, size)| art.width() >= *size)
        .map(|(art, size)| crate::appicon::shrink(art, size))
        .collect();
    let mut head = vec![0, 0, 1, 0];
    head.extend((frames.len() as u16).to_le_bytes());
    let mut data = Vec::new();
    for frame in &frames {
        let (w, h) = (frame.width() as usize, frame.height() as usize);
        let at = data.len();
        // BITMAPINFOHEADER; the height counts the colours and the mask.
        for field in [40, w as u32, 2 * h as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] {
            data.extend(field.to_le_bytes());
        }
        let rows = || frame.rgba().chunks_exact(w * 4).rev();
        for px in rows().flat_map(|row| row.as_chunks::<4>().0) {
            data.extend([px[2], px[1], px[0], px[3]]);
        }
        // One bit per pixel, set where transparent; rows end on 4 bytes.
        for row in rows() {
            let mut bits = vec![0u8; w.div_ceil(32) * 4];
            for (x, px) in row.as_chunks::<4>().0.iter().enumerate() {
                if px[3] == 0 {
                    bits[x / 8] |= 0x80 >> (x % 8);
                }
            }
            data.extend(bits);
        }
        // 256 is written as 0.
        head.extend([w as u8, h as u8, 0, 0, 1, 0, 32, 0]);
        head.extend(((data.len() - at) as u32).to_le_bytes());
        head.extend(((6 + 16 * frames.len() + at) as u32).to_le_bytes());
    }
    head.extend(data);
    head
}

/// Put the logo chosen in Settings on Zeph's shortcuts, in the background.
#[cfg(windows)]
pub fn refresh(app: &tauri::AppHandle) {
    // One at a time; each run reads the settings afresh, so the last one is right.
    static RUNNING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let app = app.clone();
    std::thread::spawn(move || {
        let _guard = RUNNING.lock().unwrap_or_else(|e| e.into_inner());
        if let Err(e) = win::refresh(&app) {
            crate::dlog::log(&format!("shortcut: could not update the icon: {e}"));
        }
    });
}

#[cfg(windows)]
mod win {
    use std::hash::{Hash, Hasher};
    use std::path::{Path, PathBuf};
    use tauri::{AppHandle, Manager};
    use windows::core::{Interface, Result, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED, STGM_READWRITE,
    };
    use windows::Win32::UI::Shell::{
        IShellLinkW, SHChangeNotify, ShellLink, SHCNE_ASSOCCHANGED, SHCNE_UPDATEITEM, SHCNF_IDLIST,
        SHCNF_PATHW, SLGP_RAWPATH,
    };

    const PREFIX: &str = "shortcut-";

    pub fn refresh(app: &AppHandle) -> std::result::Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let data = app.path().app_local_data_dir().map_err(|e| e.to_string())?;
        let links = candidates(app);
        // SAFETY: balanced with CoUninitialize below; this thread is ours.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
            .ok()
            .map_err(|e| e.to_string())?;
        let ours: Vec<PathBuf> = links
            .into_iter()
            .filter(|link| wants_our_icon(link, &exe, &data))
            .collect();
        let result = if ours.is_empty() {
            Ok(())
        } else {
            icon_file(app, &exe, &data).map(|icon| {
                let mut changed = false;
                for link in ours {
                    match set_icon(&link, &icon) {
                        Ok(new) => changed |= new,
                        Err(e) => crate::dlog::log(&format!("shortcut: {}: {e}", link.display())),
                    }
                }
                if changed {
                    redraw_icons();
                }
            })
        };
        // SAFETY: every COM object above is gone.
        unsafe { CoUninitialize() };
        result
    }

    /// Zeph's .lnk files in the places Windows and our installer put them.
    fn candidates(app: &AppHandle) -> Vec<PathBuf> {
        let mut dirs = Vec::new();
        if let Ok(roaming) = app.path().config_dir() {
            let microsoft = roaming.join("Microsoft");
            dirs.push(microsoft.join(r"Internet Explorer\Quick Launch\User Pinned\TaskBar"));
            let programs = microsoft.join(r"Windows\Start Menu\Programs");
            dirs.push(programs.join("Zeph"));
            dirs.push(programs);
        }
        dirs.extend(app.path().desktop_dir());
        dirs.iter()
            .filter_map(|dir| std::fs::read_dir(dir).ok())
            .flat_map(|entries| entries.flatten().map(|e| e.path()))
            .filter(|p| {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                let name = name.to_lowercase();
                name.starts_with("zeph") && name.ends_with(".lnk")
            })
            .collect()
    }

    /// The exe for the original logo, else an .ico. Its name changes with the
    /// picture, since Windows caches icons by path.
    fn icon_file(app: &AppHandle, exe: &Path, data: &Path) -> std::result::Result<PathBuf, String> {
        let s = crate::settings::load(app);
        let choice = crate::appicon::choice(&s);
        if choice == crate::settings::ACCENTS[0] {
            return Ok(exe.to_path_buf());
        }
        let bytes = super::ico(&crate::appicon::current(app));
        let mut hash = std::hash::DefaultHasher::new();
        bytes.hash(&mut hash);
        let path = data.join(format!("{PREFIX}{choice}-{:08x}.ico", hash.finish() as u32));
        if !path.exists() {
            std::fs::create_dir_all(data)
                .and_then(|()| std::fs::write(&path, bytes))
                .map_err(|e| e.to_string())?;
        }
        Ok(path)
    }

    fn open(link: &Path) -> Result<(IShellLinkW, IPersistFile)> {
        // SAFETY: COM is initialized on this thread by `refresh`.
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            let file: IPersistFile = shell.cast()?;
            file.Load(&HSTRING::from(link), STGM_READWRITE)?;
            Ok((shell, file))
        }
    }

    fn text(buffer: &[u16]) -> String {
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        String::from_utf16_lossy(&buffer[..end])
    }

    /// It starts this exe, and its icon is the exe's or one we wrote.
    fn wants_our_icon(link: &Path, exe: &Path, data: &Path) -> bool {
        let Ok((shell, _file)) = open(link) else {
            return false;
        };
        let (mut target, mut icon, mut index) = ([0u16; 1024], [0u16; 1024], 0);
        // SAFETY: the buffers outlive the calls, which know their length.
        let read = unsafe {
            shell
                .GetPath(&mut target, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                .and_then(|()| shell.GetIconLocation(&mut icon, &mut index))
        };
        read.is_ok() && super::is_ours(&text(&target), &text(&icon), exe, data)
    }

    /// The taskbar keeps the old picture of a pinned shortcut when told only
    /// that the file changed; this makes it read its icons again.
    fn redraw_icons() {
        // SAFETY: this event takes no arguments.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }

    /// Whether the shortcut had another icon before.
    fn set_icon(link: &Path, icon: &Path) -> Result<bool> {
        let (shell, file) = open(link)?;
        let (mut now, mut index) = ([0u16; 1024], 0);
        // SAFETY: as above; the path handed to SHChangeNotify is NUL-terminated
        // and lives until the call returns.
        unsafe {
            shell.GetIconLocation(&mut now, &mut index)?;
            if super::same(&text(&now), icon) && index == 0 {
                return Ok(false);
            }
            shell.SetIconLocation(&HSTRING::from(icon), 0)?;
            file.Save(None, true)?;
            let path = HSTRING::from(link);
            SHChangeNotify(
                SHCNE_UPDATEITEM,
                SHCNF_PATHW,
                Some(path.as_ptr().cast()),
                None,
            );
        }
        crate::dlog::log("shortcut: icon updated");
        Ok(true)
    }

    #[cfg(test)]
    #[test]
    fn windows_reads_every_size_of_our_ico() {
        use windows::Win32::UI::WindowsAndMessaging::{
            DestroyIcon, LoadImageW, HICON, IMAGE_ICON, LR_LOADFROMFILE,
        };
        let decode = |png| tauri::image::Image::from_bytes(png).unwrap();
        let icon = crate::appicon::AppIcon {
            big: decode(include_bytes!("../icons/accents/iris.png")),
            small: decode(include_bytes!("../icons/accents/iris-tray.png")),
        };
        let path = std::env::temp_dir().join(format!("zeph-ico-{}.ico", std::process::id()));
        std::fs::write(&path, super::ico(&icon)).unwrap();
        for size in super::SIZES {
            // SAFETY: reads the file just written; the icon is freed.
            unsafe {
                let name = HSTRING::from(path.as_path());
                let size = size as i32;
                let handle = LoadImageW(None, &name, IMAGE_ICON, size, size, LR_LOADFROMFILE);
                DestroyIcon(HICON(handle.unwrap().0)).unwrap();
            }
        }
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(test)]
    #[test]
    fn a_real_shortcut_gets_the_icon_and_keeps_the_rest() {
        let dir = std::env::temp_dir().join(format!("zeph-shortcut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (link, icon) = (dir.join("Zeph.lnk"), dir.join("shortcut-iris-1.ico"));
        let exe = std::env::current_exe().unwrap();
        // SAFETY: plain COM calls on this thread with buffers that outlive them.
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let shell: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shell.SetPath(&HSTRING::from(exe.as_path())).unwrap();
            shell.SetArguments(&HSTRING::from("--hidden")).unwrap();
            let file: IPersistFile = shell.cast().unwrap();
            file.Save(&HSTRING::from(link.as_path()), true).unwrap();
        }
        assert!(wants_our_icon(&link, &exe, &dir));
        assert!(!wants_our_icon(&link, Path::new(r"C:\other.exe"), &dir));
        assert!(set_icon(&link, &icon).unwrap());
        assert!(!set_icon(&link, &icon).unwrap(), "nothing left to change");
        assert!(wants_our_icon(&link, &exe, &dir), "ours again next time");
        let (shell, _file) = open(&link).unwrap();
        let (mut now, mut arguments, mut index) = ([0u16; 1024], [0u16; 64], 9);
        // SAFETY: as above.
        unsafe {
            shell.GetIconLocation(&mut now, &mut index).unwrap();
            shell.GetArguments(&mut arguments).unwrap();
        }
        assert!(super::same(&text(&now), &icon));
        assert_eq!((index, text(&arguments).as_str()), (0, "--hidden"));
        set_icon(&link, Path::new(r"D:\mine.ico")).unwrap();
        assert!(
            !wants_our_icon(&link, &exe, &dir),
            "the user's own icon stays"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg_attr(not(windows), allow(dead_code))]
fn same(a: &str, b: &std::path::Path) -> bool {
    a.to_lowercase() == b.to_string_lossy().to_lowercase()
}

/// Does a shortcut start `exe`, with an icon that is `exe`'s (an empty one means
/// that too) or one of our files in `data`?
#[cfg_attr(not(windows), allow(dead_code))]
fn is_ours(target: &str, icon: &str, exe: &std::path::Path, data: &std::path::Path) -> bool {
    let icon = std::path::Path::new(icon);
    let in_data = icon
        .parent()
        .is_some_and(|dir| same(&dir.to_string_lossy(), data));
    same(target, exe)
        && (icon.as_os_str().is_empty() || same(&icon.to_string_lossy(), exe) || in_data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ico_lists_every_size_with_data_where_it_says() {
        let art = Image::new_owned([10, 20, 30, 255].repeat(128 * 128), 128, 128);
        let file = ico(&AppIcon::same(art));
        let word = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        let count = u16::from_le_bytes([file[4], file[5]]) as usize;
        assert_eq!(count, 13, "everything but 256");
        let mut end = 6 + 16 * count;
        for (i, size) in SIZES.iter().take(count).enumerate() {
            let entry = 6 + 16 * i;
            assert_eq!(file[entry] as u32, *size);
            assert_eq!(word(entry + 12), end, "{size}: offset");
            assert_eq!(word(end + 4), *size as usize, "{size}: width");
            assert_eq!(word(end + 8), 2 * *size as usize, "{size}: height");
            assert_eq!(file[end + 40..end + 44], [30, 20, 10, 255], "{size}: BGRA");
            end += word(entry + 8);
        }
        assert_eq!(end, file.len());
    }

    #[cfg(windows)]
    #[test]
    fn only_our_own_shortcuts_with_our_own_icons_are_changed() {
        let exe = std::path::Path::new(r"C:\Program Files\Zeph\zeph.exe");
        let data = std::path::Path::new(r"C:\Users\x\AppData\Local\com.jizdanyr.zeph");
        let target = r"c:\program files\zeph\ZEPH.exe";
        assert!(is_ours(
            target,
            r"C:\Program Files\Zeph\zeph.exe",
            exe,
            data
        ));
        assert!(is_ours(target, "", exe, data));
        let written = r"C:\Users\x\AppData\Local\com.jizdanyr.zeph\shortcut-iris-1.ico";
        assert!(is_ours(target, written, exe, data));
        assert!(!is_ours(target, r"D:\icons\mine.ico", exe, data));
        assert!(!is_ours(r"D:\dev\zeph.exe", "", exe, data));
    }
}
