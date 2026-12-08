//! The thin window border Windows 11 draws around filemar's undecorated windows (GPUI draws the rest of the frame
//! and gives the maximize button its snap layouts through `WindowControlArea::Max`), and maximize / restore for the
//! places the system does not handle itself, and moving / resizing from filemar's own frame (the toolkit's
//! `start_window_move` / `start_window_resize` do nothing on Windows).

use crate::types::Handled;
use crate::window::{NativeWindow, WindowDrag};
use filemar_core::folder_colors::Rgb;
use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, IsZoomed, PostMessageW, SC_MOVE, SC_SIZE, SW_MAXIMIZE, SW_RESTORE, ShowWindowAsync, WM_SYSCOMMAND,
};

/// `DWMWA_BORDER_COLOR` value that restores the system's border.
const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

/// The color of the thin border Windows 11 draws around `window`; `None` = the system's default.
pub(super) fn set_window_border_color(window: NativeWindow, color: Option<Rgb>) {
    let RawWindowHandle::Win32(handle) = window.window else { return };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // COLORREF 0x00BBGGRR. Windows 10 ignores the attribute.
    let color: u32 = color.map_or(DWMWA_COLOR_DEFAULT, |Rgb(r, g, b)| r as u32 | (g as u32) << 8 | (b as u32) << 16);
    // SAFETY: `hwnd` is a live window of this process; the value is a 4-byte COLORREF.
    let _ = unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&color as *const u32).cast(), size_of::<u32>() as u32)
    };
}

/// Maximizes `window`, or restores it when it is maximized (the toolkit's own call only ever maximizes here).
pub(super) fn toggle_maximized(window: NativeWindow) -> Handled {
    let RawWindowHandle::Win32(handle) = window.window else { return Handled::LeftToToolkit };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // SAFETY: `hwnd` is a live window of this process.
    unsafe {
        let show = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
        let _ = ShowWindowAsync(hwnd, show);
    }
    Handled::Done
}

/// Starts the system's move / size loop for `window` with the pressed left button, as a drag on the system's own
/// frame does. `WM_SYSCOMMAND` instead of `WM_NCLBUTTONDOWN`: the toolkit hands the latter to the app as a mouse
/// down again. The low four bits of `SC_SIZE` name the edge (the `WMSZ_*` values), `SC_MOVE | 2` moves by mouse.
pub(super) fn begin_window_drag(window: NativeWindow, drag: WindowDrag) -> Handled {
    let RawWindowHandle::Win32(handle) = window.window else { return Handled::LeftToToolkit };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    let command = match drag {
        WindowDrag::Move => SC_MOVE | 2,
        WindowDrag::Left => SC_SIZE | 1,
        WindowDrag::Right => SC_SIZE | 2,
        WindowDrag::Top => SC_SIZE | 3,
        WindowDrag::TopLeft => SC_SIZE | 4,
        WindowDrag::TopRight => SC_SIZE | 5,
        WindowDrag::Bottom => SC_SIZE | 6,
        WindowDrag::BottomLeft => SC_SIZE | 7,
        WindowDrag::BottomRight => SC_SIZE | 8,
    };
    let mut at = POINT::default();
    // SAFETY: `hwnd` is a live window of this process. The toolkit captured the mouse on the button press; the
    // capture is released so the system's loop gets the pointer. Posted, so the loop starts after the toolkit has
    // finished the current mouse-down message.
    unsafe {
        let _ = GetCursorPos(&mut at);
        let _ = ReleaseCapture();
        let pos = (at.x as u16 as u32 | (at.y as u16 as u32) << 16) as isize;
        let posted = PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(pos)).is_ok();
        if posted { Handled::Done } else { Handled::LeftToToolkit }
    }
}
