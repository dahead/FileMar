//! Real input through the system for the self-test (`SendInput`), and whether the system snaps windows.

use crate::NativeWindow;
use raw_window_handle::RawWindowHandle;
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETWINARRANGING, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetCursorPos, SetForegroundWindow, SystemParametersInfoW,
};

fn hwnd(window: NativeWindow) -> Option<HWND> {
    let RawWindowHandle::Win32(handle) = window.window else { return None };
    Some(HWND(handle.hwnd.get() as *mut _))
}

/// Whether "Snap windows" is on (`SPI_GETWINARRANGING`).
pub fn window_snapping() -> Option<bool> {
    let mut on = windows::core::BOOL(0);
    // SAFETY: the action writes one BOOL to the given place.
    let done = unsafe {
        SystemParametersInfoW(
            SPI_GETWINARRANGING,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    done.is_ok().then_some(on.as_bool())
}

/// The virtual key of a key name as shortcuts write it ("win", "left", "f4", "a").
fn virtual_key(name: &str) -> Option<u16> {
    let key = match name.to_ascii_lowercase().as_str() {
        "win" | "super" => 0x5B,
        "ctrl" | "control" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        "enter" => 0x0D,
        "escape" => 0x1B,
        "tab" => 0x09,
        "space" => 0x20,
        f if f.len() > 1 && f.starts_with('f') => 0x6F + f[1..].parse::<u16>().ok().filter(|n| (1..=24).contains(n))?,
        c if c.len() == 1 && c.as_bytes()[0].is_ascii_alphanumeric() => u16::from(c.as_bytes()[0].to_ascii_uppercase()),
        _ => return None,
    };
    Some(key)
}

/// Keys whose scan code has the extended prefix (arrows, Windows key).
fn extended(vk: u16) -> bool {
    (0x21..=0x2E).contains(&vk) || vk == 0x5B || vk == 0x5C
}

fn key(vk: u16, up: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let ki = KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
}

fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    let mi = MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 };
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi } }
}

fn send(inputs: &[INPUT]) -> bool {
    // SAFETY: the slice holds fully initialized INPUT values of the size passed.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) as usize == inputs.len() }
}

/// Presses the keys of `keys` in order and lets them go in reverse order, to the foreground window.
pub fn send_chord(keys: &[&str]) -> bool {
    let Some(vks) = keys.iter().map(|k| virtual_key(k)).collect::<Option<Vec<u16>>>() else { return false };
    let mut inputs: Vec<INPUT> = vks.iter().map(|&vk| key(vk, false)).collect();
    inputs.extend(vks.iter().rev().map(|&vk| key(vk, true)));
    !vks.is_empty() && send(&inputs)
}

/// Brings `window` to the front and clicks `count` times at `at` (physical pixels of its client area).
pub fn send_click(window: NativeWindow, at: (i32, i32), count: u32) -> bool {
    let Some(hwnd) = hwnd(window) else { return false };
    // SAFETY: `hwnd` is a live window of this process; the point is a plain value.
    unsafe {
        let mut point = POINT { x: at.0, y: at.1 };
        if !ClientToScreen(hwnd, &mut point).as_bool() {
            return false;
        }
        let _ = SetForegroundWindow(hwnd);
        if SetCursorPos(point.x, point.y).is_err() {
            return false;
        }
    }
    let clicks: Vec<INPUT> =
        (0..count).flat_map(|_| [mouse(MOUSEEVENTF_LEFTDOWN), mouse(MOUSEEVENTF_LEFTUP)]).collect();
    send(&clicks)
}

#[cfg(test)]
mod tests {
    use super::virtual_key;

    #[test]
    fn key_names_map_to_virtual_keys() {
        assert_eq!(virtual_key("Win"), Some(0x5B));
        assert_eq!(virtual_key("left"), Some(0x25));
        assert_eq!(virtual_key("f4"), Some(0x73));
        assert_eq!(virtual_key("t"), Some(u16::from(b'T')));
        assert_eq!((virtual_key("f25"), virtual_key("nope")), (None, None));
    }
}
