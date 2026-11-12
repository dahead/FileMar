//! The thin window border Windows 11 draws around filemar's undecorated windows (GPUI draws the rest of the frame
//! and gives the maximize button its snap layouts through `WindowControlArea::Max`), and maximize / restore for the
//! places the system does not handle itself.

use crate::NativeWindow;
use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
use windows::Win32::UI::WindowsAndMessaging::{IsZoomed, SW_MAXIMIZE, SW_RESTORE, ShowWindowAsync};

/// `DWMWA_BORDER_COLOR` value that restores the system's border.
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

/// The color of the thin border Windows 11 draws around `window`; `None` = the system's default.
pub fn set_window_border_color(window: NativeWindow, rgb: Option<[u8; 3]>) {
    let RawWindowHandle::Win32(handle) = window.window else { return };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // COLORREF 0x00BBGGRR. Windows 10 ignores the attribute.
    let color: u32 = rgb.map_or(DWMWA_COLOR_DEFAULT, |[r, g, b]| r as u32 | (g as u32) << 8 | (b as u32) << 16);
    // SAFETY: `hwnd` is a live window of this process; the value is a 4-byte COLORREF.
    let _ = unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&color as *const u32).cast(), size_of::<u32>() as u32)
    };
}

/// Maximizes `window`, or restores it when it is maximized (the toolkit's own call only ever maximizes here).
pub fn toggle_maximized(window: NativeWindow) -> bool {
    let RawWindowHandle::Win32(handle) = window.window else { return false };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // SAFETY: `hwnd` is a live window of this process.
    unsafe {
        let show = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
        let _ = ShowWindowAsync(hwnd, show);
    }
    true
}
