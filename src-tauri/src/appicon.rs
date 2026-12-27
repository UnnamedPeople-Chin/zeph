//! A custom app icon (issue #54): one PNG for the whole app, chosen in Settings.
//!
//! The chosen file is validated and *copied* into the config dir, so the user's
//! original can move or vanish. The icon is applied at startup, when a window is
//! built, and at once when the setting changes:
//! - macOS: the Dock icon (`NSApplication.applicationIconImage`). The Dock
//!   unread badge (`badge.rs`) is the dock *tile's* badge label, drawn over
//!   whatever icon is shown, so both keep working together.
//! - Windows: the icon of every Zeph window, which is what the taskbar and
//!   Alt-Tab show. The taskbar overlay badge is a separate per-window overlay.
//! - Linux: the window icon. Wayland compositors ignore it and show the
//!   `.desktop` file's icon instead, so there only X11 sessions change.
//!
//! Windows takes a pinned app's taskbar icon from its shortcut: see `shortcut`.
//!
//! Without a custom PNG the icon is Zeph's logo in the colour chosen in Settings
//! (see `look`). The tray follows that colour but never shows the custom PNG.

use crate::settings::Settings;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::image::Image;
use tauri::{AppHandle, Manager};

pub const DEFAULT_ICON: &[u8] = include_bytes!("../icons/128x128@2x.png");
const FILE_NAME: &str = "app-icon.png";
pub const MAX_BYTES: usize = 5 * 1024 * 1024;
pub const MAX_PIXELS: u32 = 1024;
pub const MIN_PIXELS: u32 = 32;

/// What was last applied: `custom` or the logo's colour. Lets settings saves that
/// do not touch the icon (zoom, language…) skip re-decoding the PNG.
static APPLIED: Mutex<Option<String>> = Mutex::new(None);

pub fn choice(s: &Settings) -> &str {
    if s.custom_icon {
        "custom"
    } else {
        crate::look::logo_accent(s)
    }
}

fn custom_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join(FILE_NAME))
}

/// PNG width and height from the IHDR chunk, read before any decoding so a huge
/// image is refused without being inflated.
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != SIG || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let h = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((w, h))
}

/// Accept only a PNG that decodes, is square, and is of sane size.
pub fn validate(bytes: &[u8]) -> Result<(), String> {
    use crate::i18n::{tr, trf};
    if bytes.len() > MAX_BYTES {
        return Err(tr("A imagem tem mais de 5 MB.").into_owned());
    }
    let (w, h) =
        png_size(bytes).ok_or_else(|| tr("O arquivo não é uma imagem PNG.").into_owned())?;
    if w != h {
        return Err(tr("A imagem precisa ser quadrada.").into_owned());
    }
    if w > MAX_PIXELS {
        return Err(trf(
            "A imagem é grande demais (máximo {0} px).",
            &[&MAX_PIXELS],
        ));
    }
    if w < MIN_PIXELS {
        return Err(trf(
            "A imagem é pequena demais (mínimo {0} px).",
            &[&MIN_PIXELS],
        ));
    }
    Image::from_bytes(bytes).map_err(|_| tr("Não foi possível ler a imagem PNG.").into_owned())?;
    Ok(())
}

/// The stored custom PNG, if it is still there and valid.
fn custom_bytes(app: &AppHandle) -> Option<Vec<u8>> {
    let bytes = std::fs::read(custom_path(app)?).ok()?;
    match validate(&bytes) {
        Ok(()) => Some(bytes),
        Err(_) => {
            crate::dlog::log("app icon: stored custom icon is invalid, using the default");
            None
        }
    }
}

/// Bytes of the icon the settings ask for; the default when there is no usable
/// custom one.
#[cfg(target_os = "macos")]
fn wanted_bytes(app: &AppHandle, s: &Settings) -> Vec<u8> {
    if s.custom_icon {
        if let Some(b) = custom_bytes(app) {
            return b;
        }
    }
    crate::look::logo_png(s).to_vec()
}

/// A window's icon: `big` for the taskbar and Alt+Tab, `small` (up to 32 px) for
/// title bars, where Zeph's logo has its own, bolder artwork.
#[derive(Clone)]
pub struct AppIcon {
    pub big: Image<'static>,
    pub small: Image<'static>,
}

impl AppIcon {
    pub fn same(image: Image<'static>) -> Self {
        Self {
            small: image.clone(),
            big: image,
        }
    }
}

/// The icon the settings ask for.
pub fn current(app: &AppHandle) -> AppIcon {
    let s = crate::settings::load(app);
    if s.custom_icon {
        if let Some(image) = custom_bytes(app).and_then(|b| Image::from_bytes(&b).ok()) {
            return AppIcon::same(image);
        }
    }
    let decode = |png| Image::from_bytes(png).expect("the bundled icon decodes");
    AppIcon {
        big: decode(crate::look::logo_png(&s)),
        small: decode(crate::look::small_png(&s)),
    }
}

/// The icon of one account's own window (issue #54): the account's profile
/// photo when it has one, so its taskbar entry and Alt+Tab tile tell accounts
/// apart; otherwise the app icon. macOS has no per-window icons (the Dock icon
/// is app-wide), so there it is always the app icon.
pub fn for_account(app: &AppHandle, id: &str) -> AppIcon {
    if cfg!(target_os = "macos") {
        return current(app);
    }
    crate::accountphoto::image(app, id).map_or_else(|| current(app), AppIcon::same)
}

/// `window.set_icon`, plus the Windows taskbar icon (see [`set_taskbar_icon`]).
pub fn set_window_icon(window: &tauri::Window, icon: &AppIcon) {
    let _ = window.set_icon(icon.big.clone());
    set_taskbar_icon(window, icon);
}

/// `image` shrunk to `size` pixels by averaging every source pixel. Left to
/// itself, Windows shrinks an icon by dropping pixels, which leaves the 16-32 px
/// tray and title-bar icons with jagged edges. Never enlarges.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn shrink(image: &Image<'_>, size: u32) -> Image<'static> {
    let (w, h, src) = (image.width(), image.height(), image.rgba());
    if size == 0 || w <= size || h <= size {
        return Image::new_owned(src.to_vec(), w, h);
    }
    // For each output pixel, the source pixels it covers and how much of each.
    let spans = |len: u32| -> Vec<Vec<(usize, f32)>> {
        let step = len as f32 / size as f32;
        (0..size)
            .map(|i| {
                let (from, to) = (i as f32 * step, (i + 1) as f32 * step);
                (from as u32..(to.ceil() as u32).min(len))
                    .map(|p| (p as usize, to.min((p + 1) as f32) - from.max(p as f32)))
                    .collect()
            })
            .collect()
    };
    let (columns, rows) = (spans(w), spans(h));
    let mut out = Vec::with_capacity((size * size * 4) as usize);
    for row in &rows {
        for column in &columns {
            // Colour weighted by alpha, so transparent pixels do not darken edges.
            let (mut rgb, mut alpha, mut area) = ([0f32; 3], 0f32, 0f32);
            for &(y, wy) in row {
                for &(x, wx) in column {
                    let px = &src[(y * w as usize + x) * 4..][..4];
                    let a = wy * wx * px[3] as f32;
                    for (sum, &c) in rgb.iter_mut().zip(px) {
                        *sum += c as f32 * a;
                    }
                    alpha += a;
                    area += wy * wx;
                }
            }
            out.extend(rgb.map(|c| (c / alpha.max(f32::EPSILON)).round() as u8));
            out.push((alpha / area).round() as u8);
        }
    }
    Image::new_owned(out, size, size)
}

/// `image` at the size Windows shows in the tray and in title bars (16 px at
/// 100 % scaling, 20 px at 125 %…). Unchanged elsewhere.
pub fn small(image: Image<'_>) -> Image<'_> {
    #[cfg(windows)]
    return at_metric(&image, windows::Win32::UI::WindowsAndMessaging::SM_CXSMICON);
    #[cfg(not(windows))]
    image
}

// ponytail: the main display's scaling; a display with another one rescales it.
#[cfg(windows)]
fn at_metric(
    image: &Image<'_>,
    metric: windows::Win32::UI::WindowsAndMessaging::SYSTEM_METRICS_INDEX,
) -> Image<'static> {
    // SAFETY: no pointers; returns 0 on failure, which leaves the image alone.
    let size = unsafe { windows::Win32::UI::WindowsAndMessaging::GetSystemMetrics(metric) };
    shrink(image, size.max(0) as u32)
}

/// `image` with a filled `dot` in its bottom-right corner. The white ring keeps the
/// dot apart from the icon, and from a dark title bar. Unchanged without a dot.
#[cfg_attr(not(windows), allow(dead_code))]
fn with_dot(image: &Image<'_>, dot: Option<[u8; 3]>) -> Image<'static> {
    let (w, h, mut rgba) = (image.width(), image.height(), image.rgba().to_vec());
    if let Some(dot) = dot {
        let size = w.min(h) as f32;
        let radius = size * 0.28;
        let (cx, cy) = (w as f32 - radius, h as f32 - radius);
        for (i, px) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let (x, y) = (i as u32 % w, i as u32 / w);
            let away = (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy);
            for (colour, radius) in [([255; 3], radius), (dot, radius - size / 16.0)] {
                // How much of the pixel the circle covers, for a smooth edge.
                let over = (radius - away + 0.5).clamp(0.0, 1.0);
                if over == 0.0 {
                    continue;
                }
                let under = f32::from(px[3]) / 255.0 * (1.0 - over);
                for (c, new) in px.iter_mut().zip(colour) {
                    let mixed = f32::from(new) * over + f32::from(*c) * under;
                    *c = (mixed / (over + under)).round() as u8;
                }
                px[3] = ((over + under) * 255.0).round() as u8;
            }
        }
    }
    Image::new_owned(rgba, w, h)
}

/// The shown account's colour as a dot on the title-bar icon, `None` for no dot.
/// It stays when the icon changes. The taskbar's icon never has one.
#[cfg(windows)]
pub fn set_dot(window: &tauri::Window, dot: Option<[u8; 3]>) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || win_icon::set_dot(&target, dot));
}

/// Windows (issue #117): the taskbar button shows a window's ICON_BIG, but
/// tauri's `icon()` / `set_icon()` go to tao's `set_window_icon`, which sets
/// ICON_SMALL only. With no big icon and no class icon the taskbar falls back
/// to the shell's blank-window icon. Put both on, at the size Windows asks for
/// (see [`shrink`]).
/// Call it after building a window and whenever its icon changes; elsewhere
/// it does nothing.
pub fn set_taskbar_icon(window: &tauri::Window, icon: &AppIcon) {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{SM_CXICON, SM_CXSMICON};
        let big = at_metric(&icon.big, SM_CXICON);
        let small = at_metric(&icon.small, SM_CXSMICON);
        let target = window.clone();
        let _ = window.run_on_main_thread(move || {
            win_icon::set(&target, &big, win_icon::BIG);
            win_icon::set_small(&target, small);
        });
    }
    #[cfg(not(windows))]
    let _ = (window, icon);
}

/// The WM_SETICON half of [`set_taskbar_icon`].
#[cfg(windows)]
mod win_icon {
    use std::collections::BTreeMap;
    use std::sync::Mutex;
    use tauri::image::Image;
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL, WM_SETICON,
    };

    pub const BIG: u32 = ICON_BIG;

    /// The icons we last gave each window ((HWND, kind), HICON), freed once
    /// replaced. A few entries: two per window that ever had an icon set.
    static OURS: Mutex<Vec<((isize, u32), isize)>> = Mutex::new(Vec::new());

    /// What a window's title-bar icon is drawn from.
    struct TitleBar {
        icon: Image<'static>,
        dot: Option<[u8; 3]>,
    }

    /// By window label.
    static TITLE_BARS: Mutex<BTreeMap<String, TitleBar>> = Mutex::new(BTreeMap::new());

    /// A new title-bar icon, with the dot the window already has. Main thread only.
    pub fn set_small(window: &tauri::Window, icon: Image<'static>) {
        let image = {
            let mut bars = TITLE_BARS.lock().unwrap_or_else(|e| e.into_inner());
            let dot = bars.get(window.label()).and_then(|bar| bar.dot);
            let image = super::with_dot(&icon, dot);
            bars.insert(window.label().to_string(), TitleBar { icon, dot });
            image
        };
        set(window, &image, ICON_SMALL);
    }

    /// Does nothing when the dot stays the same: titles are refreshed with every
    /// unread count. Main thread only.
    pub fn set_dot(window: &tauri::Window, dot: Option<[u8; 3]>) {
        let image = {
            let mut bars = TITLE_BARS.lock().unwrap_or_else(|e| e.into_inner());
            match bars.get_mut(window.label()) {
                Some(bar) if bar.dot != dot => {
                    bar.dot = dot;
                    super::with_dot(&bar.icon, dot)
                }
                _ => return,
            }
        };
        set(window, &image, ICON_SMALL);
    }

    /// Main thread only.
    pub fn set(window: &tauri::Window, image: &Image<'_>, kind: u32) {
        let Ok(hwnd) = window.hwnd() else {
            return;
        };
        let Some((and_mask, bgra)) =
            super::icon_planes(image.rgba(), image.width(), image.height())
        else {
            return;
        };
        // SAFETY: both buffers cover width x height pixels, laid out the way
        // tao builds its ICON_SMALL (32-bit BGRA plus a mask).
        let Ok(icon) = (unsafe {
            CreateIcon(
                None,
                image.width() as i32,
                image.height() as i32,
                1,
                32,
                and_mask.as_ptr(),
                bgra.as_ptr(),
            )
        }) else {
            return;
        };
        // SAFETY: a live top-level window of this process, on its own thread.
        unsafe {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(kind as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
        let key = (hwnd.0 as isize, kind);
        let mut ours = OURS.lock().unwrap_or_else(|e| e.into_inner());
        match ours.iter_mut().find(|(h, _)| *h == key) {
            Some(slot) => {
                let old = std::mem::replace(&mut slot.1, icon.0 as isize);
                // SAFETY: an icon we created and the window no longer uses.
                unsafe {
                    let _ = DestroyIcon(HICON(old as _));
                }
            }
            None => ours.push((key, icon.0 as isize)),
        }
    }
}

/// RGBA pixels as the two planes `CreateIcon` takes for a 32-bit icon: the
/// AND mask (one byte per pixel, the inverted alpha, as tao does) and the
/// colour plane in BGRA order. `None` when the buffer does not match the size.
#[cfg_attr(not(windows), allow(dead_code))]
fn icon_planes(rgba: &[u8], width: u32, height: u32) -> Option<(Vec<u8>, Vec<u8>)> {
    let pixels = (width as usize).checked_mul(height as usize)?;
    if pixels == 0 || rgba.len() != pixels.checked_mul(4)? {
        return None;
    }
    let mut bgra = rgba.to_vec();
    let mut and_mask = Vec::with_capacity(pixels);
    for px in bgra.as_chunks_mut::<4>().0 {
        and_mask.push(px[3].wrapping_sub(u8::MAX));
        px.swap(0, 2);
    }
    Some((and_mask, bgra))
}

/// Re-apply one account's window icon (after its photo changed). Covers the
/// per-account window and a window detached from the single window.
pub fn apply_account(app: &AppHandle, id: &str) {
    if cfg!(target_os = "macos") {
        return;
    }
    let icon = for_account(app, id);
    for label in [crate::accounts::window_label(id), format!("detached-{id}")] {
        if let Some(window) = app.get_window(&label) {
            set_window_icon(&window, &icon);
        }
    }
}

/// Put the wanted icon on every window (and the Dock on macOS). `force` redoes
/// it even when the choice has not changed (a new PNG).
pub fn apply(app: &AppHandle, s: &Settings, force: bool) {
    let choice = choice(s);
    {
        let mut applied = APPLIED.lock().unwrap_or_else(|e| e.into_inner());
        if !force && applied.as_deref() == Some(choice) {
            return;
        }
        *applied = Some(choice.to_string());
    }
    crate::tray::refresh_badge(app);
    let icon = current(app);
    for window in app.windows().into_values() {
        set_window_icon(&window, &icon);
    }
    #[cfg(windows)]
    {
        crate::shortcut::refresh(app);
        crate::aumid::refresh_logo(app, s);
    }
    // Accounts with a photo keep it on their own window.
    for account in crate::accounts::load(app).accounts {
        apply_account(app, &account.id);
    }
    #[cfg(target_os = "macos")]
    set_dock_icon(
        app,
        (choice != crate::settings::ACCENTS[0]).then(|| wanted_bytes(app, s)),
    );
}

/// Dock icon from PNG bytes; `None` restores the bundle's own icon.
#[cfg(target_os = "macos")]
fn set_dock_icon(app: &AppHandle, png: Option<Vec<u8>>) {
    use objc2::runtime::{AnyClass, AnyObject};
    let _ = app.run_on_main_thread(move || unsafe {
        let ns_app: *mut AnyObject = objc2::msg_send![
            AnyClass::get(c"NSApplication").expect("NSApplication class"),
            sharedApplication
        ];
        let image: *mut AnyObject = match &png {
            Some(bytes) => {
                let data: *mut AnyObject = objc2::msg_send![
                    AnyClass::get(c"NSData").expect("NSData class"),
                    dataWithBytes: bytes.as_ptr().cast::<std::ffi::c_void>(),
                    length: bytes.len()
                ];
                let alloc: *mut AnyObject =
                    objc2::msg_send![AnyClass::get(c"NSImage").expect("NSImage class"), alloc];
                objc2::msg_send![alloc, initWithData: data]
            }
            None => std::ptr::null_mut(),
        };
        let _: () = objc2::msg_send![ns_app, setApplicationIconImage: image];
        if !image.is_null() {
            // The app keeps its own reference.
            let _: () = objc2::msg_send![image, release];
        }
    });
}

/// Store a validated PNG as the app icon and apply it.
pub fn set_custom(app: &AppHandle, bytes: &[u8]) -> Result<(), String> {
    validate(bytes)?;
    let path = custom_path(app).ok_or("no config dir")?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_extension("png.tmp");
    std::fs::write(&tmp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

/// Delete the stored copy.
pub fn clear_custom(app: &AppHandle) {
    if let Some(path) = custom_path(app) {
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn header(w: u32, h: u32) -> Vec<u8> {
        let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        b.extend(w.to_be_bytes());
        b.extend(h.to_be_bytes());
        b
    }

    #[test]
    fn the_bundled_icon_is_valid() {
        assert_eq!(validate(DEFAULT_ICON), Ok(()));
    }

    #[test]
    fn taskbar_icon_planes_are_bgra_with_an_inverted_alpha_mask() {
        // Two pixels: opaque red, transparent blue.
        let rgba = [255, 0, 0, 255, 0, 0, 255, 0];
        let (mask, bgra) = icon_planes(&rgba, 2, 1).unwrap();
        assert_eq!(bgra, [0, 0, 255, 255, 255, 0, 0, 0]);
        assert_eq!(mask, [0, 1]);
        // The bundled icon converts at its real size.
        let image = Image::from_bytes(DEFAULT_ICON).unwrap();
        let (mask, bgra) = icon_planes(image.rgba(), image.width(), image.height()).unwrap();
        assert_eq!(mask.len() as u32, image.width() * image.height());
        assert_eq!(bgra.len(), image.rgba().len());
    }

    #[test]
    fn taskbar_icon_planes_refuse_a_size_mismatch() {
        assert!(icon_planes(&[0; 8], 2, 2).is_none());
        assert!(icon_planes(&[], 0, 0).is_none());
    }

    #[test]
    fn shrinking_averages_and_keeps_edge_colours() {
        // Left half opaque red, right half transparent (its green must not show).
        let row = [
            [255, 0, 0, 255],
            [255, 0, 0, 255],
            [255, 0, 0, 255],
            [0, 255, 0, 0],
        ];
        let src = Image::new_owned(row.repeat(4).concat(), 4, 4);
        let out = shrink(&src, 2);
        assert_eq!((out.width(), out.height()), (2, 2));
        assert_eq!(out.rgba()[..8], [255, 0, 0, 255, 255, 0, 0, 128]);
        // A size that does not divide evenly, and one that would enlarge.
        assert_eq!(shrink(&src, 3).rgba().len(), 3 * 3 * 4);
        assert_eq!(shrink(&src, 3).rgba()[..4], [255, 0, 0, 255]);
        assert_eq!(shrink(&src, 16).width(), 4);
        assert_eq!(shrink(&src, 0).width(), 4);
    }

    #[test]
    fn the_dot_sits_in_the_corner_in_the_account_colour() {
        let green = [0x1D, 0xAA, 0x61];
        for size in [16, 20, 32] {
            let icon = Image::new_owned([0, 0, 0, 255].repeat((size * size) as usize), size, size);
            let out = with_dot(&icon, Some(green));
            assert_eq!((out.width(), out.height()), (size, size));
            let at = |x: u32, y: u32| &out.rgba()[((y * size + x) * 4) as usize..][..4];
            let middle = (size as f32 * 0.72) as u32;
            assert_eq!(at(middle, middle), [0x1D, 0xAA, 0x61, 255], "{size} px");
            // The ring is lighter than both the dot and the icon.
            let ring = at(middle, size - 1);
            assert!(ring[..3].iter().all(|c| *c > 0xAA), "{size} px: {ring:?}");
            // The rest of the icon is as it was.
            let half = size / 2 - 2;
            for (x, y) in [(0, 0), (half, half), (size - 1, 0), (0, size - 1)] {
                assert_eq!(at(x, y), [0, 0, 0, 255], "{size} px at {x},{y}");
            }
        }
    }

    #[test]
    fn the_dot_is_solid_on_a_see_through_icon_and_absent_without_a_colour() {
        let icon = Image::new_owned(vec![0; 16 * 16 * 4], 16, 16);
        let out = with_dot(&icon, Some([0xEF, 0x44, 0x44]));
        assert_eq!(
            out.rgba()[(11 * 16 + 11) * 4..][..4],
            [0xEF, 0x44, 0x44, 255]
        );
        assert_eq!(out.rgba()[..4], [0; 4]);
        let icon = Image::from_bytes(DEFAULT_ICON).unwrap();
        assert_eq!(with_dot(&icon, None).rgba(), icon.rgba());
    }

    #[test]
    fn rejects_non_png_oversize_nonsquare_and_extreme_sizes() {
        assert!(validate(b"GIF89a....................").is_err());
        assert!(validate(b"").is_err());
        assert!(validate(&vec![0u8; MAX_BYTES + 1]).is_err());
        assert!(validate(&header(64, 32)).is_err(), "not square");
        assert!(validate(&header(2048, 2048)).is_err(), "too large");
        assert!(validate(&header(16, 16)).is_err(), "too small");
    }

    #[test]
    fn a_truncated_png_with_a_sane_header_does_not_decode() {
        assert!(validate(&header(256, 256)).is_err());
    }

    #[test]
    fn reads_the_size_from_the_header() {
        assert_eq!(png_size(&header(300, 200)), Some((300, 200)));
        assert_eq!(png_size(DEFAULT_ICON), Some((256, 256)));
    }
}
