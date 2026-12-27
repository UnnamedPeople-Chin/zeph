//! Windows: show the shown account's colour on its window, so with several accounts
//! it is clear at a glance which one is open: as a dot on the title-bar icon and, on
//! Windows 11, as the window border. With a single account there is no dot and the
//! system border is kept. Older Windows ignores the border attribute.

use crate::accounts;
use tauri::{AppHandle, Window};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_BORDER_COLOR};

/// The account colours as COLORREF (0x00BBGGRR), in [`accounts::COLOURS`] order.
const PALETTE: [u32; 6] = [
    0x0061AA1D, // green  #1DAA61
    0x00F6823B, // blue   #3B82F6
    0x000B9EF5, // amber  #F59E0B
    0x00F755A8, // purple #A855F7
    0x00A6B814, // teal   #14B8A6
    0x004444EF, // red    #EF4444
];
/// DWMWA_COLOR_DEFAULT: hand the border back to the system.
const SYSTEM: u32 = 0xFFFF_FFFF;

/// Border for a window showing the account with `colour` among `count`.
fn colour(colour: Option<u8>, count: usize) -> u32 {
    match colour {
        Some(i) if count > 1 => PALETTE[usize::from(i) % PALETTE.len()],
        _ => SYSTEM,
    }
}

/// A border colour as the RGB of the dot, `None` for the system's border.
fn dot(border: u32) -> Option<[u8; 3]> {
    let [r, g, b, _] = border.to_le_bytes();
    (border != SYSTEM).then_some([r, g, b])
}

pub fn apply(app: &AppHandle, window: &Window, label: &str) {
    let file = accounts::load(app);
    let shown = accounts::id_from_label(label).and_then(|id| accounts::colour_of(&file, id));
    let value = colour(shown, file.accounts.len());
    crate::appicon::set_dot(window, dot(value));
    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: a valid top-level HWND and a u32 COLORREF of the size passed.
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            (&value as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_account_keeps_the_system_border() {
        assert_eq!(colour(Some(0), 1), SYSTEM);
        assert_eq!(colour(None, 3), SYSTEM);
    }

    #[test]
    fn accounts_get_distinct_colours_and_wrap() {
        assert_eq!(colour(Some(0), 2), PALETTE[0]);
        assert_ne!(colour(Some(0), 2), colour(Some(1), 2));
        assert_eq!(colour(Some(6), 7), PALETTE[0]);
    }

    #[test]
    fn the_dot_has_the_colour_of_the_border() {
        assert_eq!(dot(colour(Some(0), 2)), Some([0x1D, 0xAA, 0x61]));
        assert_eq!(dot(colour(Some(5), 2)), Some([0xEF, 0x44, 0x44]));
        assert_eq!(dot(colour(Some(0), 1)), None, "a single account");
        assert_eq!(dot(colour(None, 2)), None);
    }
}
