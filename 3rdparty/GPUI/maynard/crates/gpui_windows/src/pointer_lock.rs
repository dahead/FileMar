//! Pointer lock for relative mouse input (first-person mouse look).
//!
//! The cursor is clipped to a one-pixel rectangle at the lock point, so it stays where it was
//! locked (buttons and the wheel keep arriving there as ordinary messages) and never moves
//! over other windows, and it is hidden. The motion comes from raw input (`WM_INPUT`), which
//! reports the mouse's own movement and so never stops at a screen edge. The lock ends with
//! `unlock_pointer`, or when the window is deactivated, loses the focus or is destroyed.

use std::sync::atomic::Ordering;

use gpui::{PlatformInput, PointerMotionEvent, point, px};
use gpui_util::ResultExt;
use windows::Win32::{
    Foundation::*,
    UI::{
        Input::{KeyboardAndMouse::GetActiveWindow, *},
        WindowsAndMessaging::*,
    },
};

use crate::*;

/// The HID usage of mice: generic desktop page, mouse usage.
const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;

#[derive(Clone, Copy)]
pub(crate) struct PointerLock {
    /// The lock point in screen coordinates.
    point: POINT,
    /// The previous position of an absolute pointing device (remote desktop, virtual machine
    /// tablet), in its normalized 0..=65535 coordinates.
    last_absolute: Option<POINT>,
}

impl WindowsWindowInner {
    /// Locks the pointer to `hwnd`, which must be the active window. Returns false, changing
    /// nothing, when it is not or when Windows refuses raw input or the cursor clip.
    pub(crate) fn lock_pointer(&self, hwnd: HWND) -> bool {
        if self.state.pointer_lock.get().is_some() {
            return true;
        }
        if unsafe { GetActiveWindow() } != hwnd {
            return false;
        }
        let mut point = POINT::default();
        if unsafe { GetCursorPos(&mut point) }.log_err().is_none() {
            return false;
        }
        if register_raw_mouse(Some(hwnd)).log_err().is_none() {
            return false;
        }
        let clip = RECT {
            left: point.x,
            top: point.y,
            right: point.x + 1,
            bottom: point.y + 1,
        };
        if unsafe { ClipCursor(Some(&clip)) }.log_err().is_none() {
            register_raw_mouse(None).log_err();
            return false;
        }
        self.state.pointer_lock.set(Some(PointerLock {
            point,
            last_absolute: None,
        }));
        unsafe { SetCursor(None) };
        true
    }

    /// Releases the pointer lock, if any, and shows the cursor again at the lock point.
    pub(crate) fn unlock_pointer(&self) {
        let Some(lock) = self.state.pointer_lock.take() else {
            return;
        };
        unsafe { ClipCursor(None) }.log_err();
        unsafe { SetCursorPos(lock.point.x, lock.point.y) }.log_err();
        register_raw_mouse(None).log_err();
        let cursor = if self.state.cursor_visible.load(Ordering::Relaxed) {
            self.state.current_cursor.get()
        } else {
            None
        };
        unsafe { SetCursor(cursor) };
    }

    pub(crate) fn is_pointer_locked(&self) -> bool {
        self.state.pointer_lock.get().is_some()
    }

    /// `WM_INPUT`: turns raw mouse motion into a pointer motion event while the pointer is
    /// locked. Always lets `DefWindowProc` run afterwards, which raw input needs for cleanup.
    pub(crate) fn handle_raw_input_msg(&self, lparam: LPARAM) -> Option<isize> {
        let mut lock = self.state.pointer_lock.get()?;
        let mut input = RAWINPUT::default();
        let mut size = std::mem::size_of::<RAWINPUT>() as u32;
        let read = unsafe {
            GetRawInputData(
                HRAWINPUT(lparam.0 as _),
                RID_INPUT,
                Some(&mut input as *mut RAWINPUT as *mut _),
                &mut size,
                std::mem::size_of::<RAWINPUTHEADER>() as u32,
            )
        };
        if read == u32::MAX || input.header.dwType != RIM_TYPEMOUSE.0 {
            return None;
        }
        let mouse = unsafe { input.data.mouse };
        let (dx, dy) = if mouse.usFlags.0 & MOUSE_MOVE_ABSOLUTE.0 != 0 {
            let position = POINT {
                x: mouse.lLastX,
                y: mouse.lLastY,
            };
            let previous = lock.last_absolute.replace(position);
            self.state.pointer_lock.set(Some(lock));
            let previous = previous?;
            let (width, height) = if mouse.usFlags.0 & MOUSE_VIRTUAL_DESKTOP.0 != 0 {
                (SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN)
            } else {
                (SM_CXSCREEN, SM_CYSCREEN)
            };
            let width = unsafe { GetSystemMetrics(width) } as f32;
            let height = unsafe { GetSystemMetrics(height) } as f32;
            (
                (position.x - previous.x) as f32 * width / 65535.0,
                (position.y - previous.y) as f32 * height / 65535.0,
            )
        } else {
            (mouse.lLastX as f32, mouse.lLastY as f32)
        };
        if dx == 0.0 && dy == 0.0 {
            return None;
        }
        // Raw counts match device pixels at the default mouse speed.
        let scale_factor = self.state.scale_factor.get();
        let event = PlatformInput::PointerMotion(PointerMotionEvent {
            delta: point(px(dx / scale_factor), px(dy / scale_factor)),
            modifiers: current_modifiers(),
        });
        if let Some(mut func) = self.state.callbacks.input.take() {
            func(event);
            self.state.callbacks.input.set(Some(func));
        }
        None
    }
}

/// Registers raw mouse input for `hwnd`, or removes the registration with `None`.
fn register_raw_mouse(hwnd: Option<HWND>) -> windows::core::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: HID_USAGE_PAGE_GENERIC,
        usUsage: HID_USAGE_GENERIC_MOUSE,
        dwFlags: if hwnd.is_some() {
            RAWINPUTDEVICE_FLAGS(0)
        } else {
            RIDEV_REMOVE
        },
        hwndTarget: hwnd.unwrap_or_default(),
    };
    unsafe { RegisterRawInputDevices(&[device], std::mem::size_of::<RAWINPUTDEVICE>() as u32) }
}
