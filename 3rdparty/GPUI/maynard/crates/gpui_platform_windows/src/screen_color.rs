//! Picking a color from the screen. A borderless window covers every screen, all but
//! transparent, with a crosshair cursor: the next click reads the pixel under the cursor from the
//! screen (layered windows, this one among them, are left out of that copy). Esc, a right click
//! or the window losing the activation cancels. The answer goes out when the button is released,
//! so the release does not reach the window below.

use std::ffi::c_void;

use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use gpui::Rgba;
use windows::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE},
            WindowsAndMessaging::*,
        },
    },
    core::*,
};

use crate::util::{get_window_long, set_window_long};
use crate::window::get_module_handle;

const PICKER_CLASS_NAME: PCWSTR = w!("Maynard::ScreenColorPicker");

/// The open picker, owned by its window (`GWLP_USERDATA`) until `WM_NCDESTROY`.
struct Pick {
    answer: Option<oneshot::Sender<Result<Option<Rgba>>>>,
    /// The color under the press, answered on the release.
    pressed: Option<Rgba>,
}

impl Pick {
    fn answer(&mut self, color: Option<Rgba>) {
        if let Some(answer) = self.answer.take() {
            answer.send(Ok(color)).ok();
        }
    }
}

/// Opens the picker; the color (or `None`: cancelled) comes through the returned channel.
pub(crate) fn pick_screen_color() -> oneshot::Receiver<Result<Option<Rgba>>> {
    let (tx, rx) = oneshot::channel();
    register_picker_class();
    let pick = Box::into_raw(Box::new(Pick {
        answer: Some(tx),
        pressed: None,
    }));
    let created = unsafe {
        CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
            PICKER_CLASS_NAME,
            None,
            WS_POPUP,
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
            None,
            None,
            Some(get_module_handle().into()),
            Some(pick as *const c_void),
        )
    };
    match created {
        Ok(hwnd) => unsafe {
            // Alpha 0 would let the clicks through; 1 of 255 is not seen.
            if let Err(error) = SetLayeredWindowAttributes(hwnd, COLORREF(0), 1, LWA_ALPHA) {
                log::error!("screen color picker: {error}");
            }
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        },
        Err(error) => {
            // The window never took the pick: it is still ours.
            let mut pick = unsafe { Box::from_raw(pick) };
            if let Some(answer) = pick.answer.take() {
                answer
                    .send(Err(anyhow!("no window to pick a color with: {error}")))
                    .ok();
            }
        }
    }
    rx
}

fn register_picker_class() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(picker_procedure),
            lpszClassName: PICKER_CLASS_NAME,
            hInstance: get_module_handle().into(),
            hCursor: unsafe { LoadCursorW(None, IDC_CROSS) }.unwrap_or_default(),
            hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
            ..Default::default()
        };
        unsafe { RegisterClassW(&wc) };
    });
}

unsafe extern "system" fn picker_procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCREATE {
        let params = unsafe { &*(lparam.0 as *const CREATESTRUCTW) };
        unsafe { set_window_long(hwnd, GWLP_USERDATA, params.lpCreateParams as isize) };
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let pick = get_window_long(hwnd, GWLP_USERDATA) as *mut Pick;
    if pick.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let close = || unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
    };
    match msg {
        WM_LBUTTONDOWN => {
            unsafe {
                (*pick).pressed = screen_pixel();
                SetCapture(hwnd);
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            unsafe {
                let color = (*pick).pressed.take().or_else(screen_pixel);
                (*pick).answer(color);
                let _ = ReleaseCapture();
            }
            close();
            LRESULT(0)
        }
        WM_RBUTTONDOWN => {
            close();
            LRESULT(0)
        }
        WM_KEYDOWN if wparam.0 == VK_ESCAPE.0 as usize => {
            close();
            LRESULT(0)
        }
        WM_ACTIVATE if wparam.0 & 0xFFFF == WA_INACTIVE as usize => {
            close();
            LRESULT(0)
        }
        WM_DESTROY => {
            // Closed without a click: cancelled.
            unsafe { (*pick).answer(None) };
            LRESULT(0)
        }
        WM_NCDESTROY => unsafe {
            set_window_long(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(pick));
            DefWindowProcW(hwnd, msg, wparam, lparam)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

/// The color of the screen's pixel under the cursor, copied without layered windows (so without
/// the picker's own window).
fn screen_pixel() -> Option<Rgba> {
    let mut at = POINT::default();
    unsafe { GetCursorPos(&mut at) }.ok()?;
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, 1, 1);
        let previous = SelectObject(memory, bitmap.into());
        let copied = BitBlt(memory, 0, 0, 1, 1, Some(screen), at.x, at.y, SRCCOPY).is_ok();
        let color = GetPixel(memory, 0, 0);
        SelectObject(memory, previous);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        (copied && color.0 != CLR_INVALID).then(|| {
            let channel = |shift: u32| ((color.0 >> shift) & 0xFF) as f32 / 255.0;
            Rgba {
                r: channel(0),
                g: channel(8),
                b: channel(16),
                a: 1.0,
            }
        })
    }
}
