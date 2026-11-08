//! Windows 11 caption behavior for the undecorated window: a window subclass reports `HTMAXBUTTON` over the app's maximize button, so hovering
//! it opens the snap layouts. The system then sends that button's mouse messages as non-client messages; the
//! subclass turns them into hover / press state for the app and maximizes or restores on release.

use crate::chrome::{ButtonState, Repaint, WindowChrome};
use crate::dnd::NativeWindow;
use raw_window_handle::RawWindowHandle;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    HTMAXBUTTON, IsZoomed, SW_MAXIMIZE, SW_RESTORE, ShowWindow, WM_MOUSEMOVE, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
    WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE,
};

const SUBCLASS_ID: usize = 0x6669_6C65; // "file"

struct State {
    /// Maximize button in client pixels; `left == i32::MIN` = none.
    rect: [AtomicI32; 4],
    hovered: AtomicBool,
    pressed: AtomicBool,
    repaint: Repaint,
}

impl State {
    fn contains(&self, p: POINT) -> bool {
        let [l, t, r, b] = self.rect.each_ref().map(|v| v.load(Ordering::Relaxed));
        l != i32::MIN && p.x >= l && p.x < r && p.y >= t && p.y < b
    }

    fn set_hovered(&self, on: bool) {
        if self.hovered.swap(on, Ordering::Relaxed) != on {
            if !on {
                self.pressed.store(false, Ordering::Relaxed);
            }
            (self.repaint)();
        }
    }
}

pub struct Chrome {
    hwnd: HWND,
    state: *const State,
}

pub fn attach(window: NativeWindow, repaint: Repaint) -> Option<Box<dyn WindowChrome>> {
    let RawWindowHandle::Win32(handle) = window.window else { return None };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    let state = Arc::new(State {
        rect: [AtomicI32::new(i32::MIN), AtomicI32::new(0), AtomicI32::new(0), AtomicI32::new(0)],
        hovered: AtomicBool::new(false),
        pressed: AtomicBool::new(false),
        repaint,
    });
    let raw = Arc::into_raw(state);
    // SAFETY: `hwnd` is a live window of this (the UI) thread; `raw` stays valid until `Chrome` is dropped, which
    // removes the subclass first.
    if !unsafe { SetWindowSubclass(hwnd, Some(subclass), SUBCLASS_ID, raw as usize) }.as_bool() {
        // SAFETY: the subclass was not installed, so nothing else holds `raw`.
        drop(unsafe { Arc::from_raw(raw) });
        return None;
    }
    Some(Box::new(Chrome { hwnd, state: raw }))
}

impl Chrome {
    fn state(&self) -> &State {
        // SAFETY: `state` comes from `Arc::into_raw` and is released only in `drop`.
        unsafe { &*self.state }
    }
}

impl WindowChrome for Chrome {
    fn set_maximize_button(&self, rect: Option<[i32; 4]>) {
        let rect = rect.unwrap_or([i32::MIN, 0, 0, 0]);
        for (slot, v) in self.state().rect.iter().zip(rect) {
            slot.store(v, Ordering::Relaxed);
        }
    }

    fn maximize_button(&self) -> ButtonState {
        let s = self.state();
        ButtonState { hovered: s.hovered.load(Ordering::Relaxed), pressed: s.pressed.load(Ordering::Relaxed) }
    }

    fn set_border_color(&self, rgb: Option<[u8; 3]>) {
        set_border_color(self.hwnd, rgb);
    }
}

/// The color of the thin border Windows 11 draws around `window`; `None` = the system's default.
pub fn set_window_border_color(window: NativeWindow, rgb: Option<[u8; 3]>) {
    if let RawWindowHandle::Win32(handle) = window.window {
        set_border_color(HWND(handle.hwnd.get() as *mut _), rgb);
    }
}

fn set_border_color(hwnd: HWND, rgb: Option<[u8; 3]>) {
    // COLORREF 0x00BBGGRR; DWMWA_COLOR_DEFAULT restores the system's border. Windows 10 ignores the attribute.
    let color: u32 = rgb.map_or(DWMWA_COLOR_DEFAULT, |[r, g, b]| r as u32 | (g as u32) << 8 | (b as u32) << 16);
    // SAFETY: `hwnd` is a live window of this process; the value is a 4-byte COLORREF.
    let _ = unsafe {
        DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, (&color as *const u32).cast(), size_of::<u32>() as u32)
    };
}

const DWMWA_COLOR_DEFAULT: u32 = 0xFFFF_FFFF;

impl Drop for Chrome {
    fn drop(&mut self) {
        // SAFETY: called on the UI thread that installed the subclass; after removal the procedure no longer runs,
        // so the state can be released. Removing from an already destroyed window only fails.
        unsafe {
            let _ = RemoveWindowSubclass(self.hwnd, Some(subclass), SUBCLASS_ID);
            drop(Arc::from_raw(self.state));
        }
    }
}

fn lparam_point(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as i16 as i32 }
}

unsafe extern "system" fn subclass(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _id: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: `data` is the `State` pointer given to `SetWindowSubclass`, alive while the subclass is installed.
    let state = unsafe { &*(data as *const State) };
    let on_button = wparam.0 == HTMAXBUTTON as usize;
    match msg {
        WM_NCHITTEST => {
            let mut p = lparam_point(lparam);
            // SAFETY: plain call on our own window.
            if unsafe { ScreenToClient(hwnd, &mut p) }.as_bool() && state.contains(p) {
                return LRESULT(HTMAXBUTTON as isize);
            }
        }
        WM_NCMOUSEMOVE => {
            if on_button {
                if !state.hovered.load(Ordering::Relaxed) {
                    let mut track = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    // SAFETY: `track` is a valid, initialized structure for this window.
                    let _ = unsafe { TrackMouseEvent(&mut track) };
                }
                state.set_hovered(true);
                return LRESULT(0);
            }
            state.set_hovered(false);
        }
        WM_NCMOUSELEAVE | WM_MOUSEMOVE => state.set_hovered(false),
        WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if on_button => {
            state.pressed.store(true, Ordering::Relaxed);
            (state.repaint)();
            return LRESULT(0);
        }
        WM_NCLBUTTONUP if on_button => {
            if state.pressed.swap(false, Ordering::Relaxed) {
                // SAFETY: plain calls on our own window.
                unsafe {
                    let command = if IsZoomed(hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                    let _ = ShowWindow(hwnd, command);
                }
            }
            (state.repaint)();
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: forwards the message unchanged to the next procedure in the chain.
    unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) }
}
