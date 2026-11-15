//! Drive letters that come or go (a stick plugged in or ejected, a share mapped, a disc inserted): the system
//! broadcasts `WM_DEVICECHANGE` to every top-level window, so a hidden one on an own thread hears it. Before, a
//! thread compared the letter mask every two seconds for the whole life of the process.

use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Storage::FileSystem::GetLogicalDrives;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW, TranslateMessage,
    WM_DEVICECHANGE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use windows::core::{PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("filemar-drive-watch");
/// `WM_DEVICECHANGE` events: a device or medium arrived, one is gone.
const DBT_DEVICEARRIVAL: usize = 0x8000;
const DBT_DEVICEREMOVECOMPLETE: usize = 0x8004;
/// `DEV_BROADCAST_HDR::dbch_devicetype` of a volume (a drive letter, also a mapped share or a disc).
const DBT_DEVTYP_VOLUME: u32 = 2;

thread_local! {
    static CHANGED: RefCell<Option<Box<dyn Fn() + Send>>> = const { RefCell::new(None) };
    static LAST_MASK: Cell<u32> = const { Cell::new(0) };
}

/// Calls `changed` (from the watch thread) when drive letters come or go or a volume's medium changes.
pub fn watch(changed: Box<dyn Fn() + Send>) {
    let spawned = std::thread::Builder::new().name("volume-watch".into()).spawn(move || {
        CHANGED.set(Some(changed));
        // SAFETY: a plain query.
        LAST_MASK.set(unsafe { GetLogicalDrives() });
        if !register_class() {
            eprintln!("filemar: cannot watch the drives (window class)");
            return;
        }
        // A hidden top-level window: message-only windows get no broadcasts. A tool window has no taskbar button.
        // SAFETY: the class is registered; all strings are static; the window lives as long as this thread.
        let created = unsafe {
            CreateWindowExW(WS_EX_TOOLWINDOW, CLASS_NAME, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, None, None)
        };
        if let Err(e) = created {
            eprintln!("filemar: cannot watch the drives: {e}");
            return;
        }
        let mut msg = MSG::default();
        // SAFETY: the standard message loop of this thread.
        while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            // SAFETY: dispatching a message this thread received.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    });
    if let Err(e) = spawned {
        eprintln!("filemar: cannot watch the drives: {e}");
    }
}

fn register_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            // SAFETY: the module handle of the running executable.
            hInstance: unsafe { GetModuleHandleW(None) }.unwrap_or_default().into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: the class structure is fully initialized and its strings are static.
        unsafe { RegisterClassW(&class) != 0 }
    })
}

/// Whether a `WM_DEVICECHANGE` concerns the drives: a volume arrived or left (its header says so), or the letter
/// mask is not what it was.
fn concerns_drives(event: usize, header: *const u32, mask_before: u32, mask_now: u32) -> bool {
    if mask_now != mask_before {
        return true;
    }
    if !matches!(event, DBT_DEVICEARRIVAL | DBT_DEVICEREMOVECOMPLETE) || header.is_null() {
        return false;
    }
    // `DEV_BROADCAST_HDR`: size, device type, reserved (32-bit fields).
    // SAFETY: for these events the system passes a valid broadcast header in `lParam`.
    unsafe { header.add(1).read_unaligned() == DBT_DEVTYP_VOLUME }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DEVICECHANGE {
        // SAFETY: a plain query.
        let now = unsafe { GetLogicalDrives() };
        let before = LAST_MASK.replace(now);
        if concerns_drives(wparam.0, lparam.0 as *const u32, before, now) {
            CHANGED.with_borrow(|changed| changed.as_ref().map(|f| f()));
        }
        return LRESULT(1);
    }
    // SAFETY: default handling of a message of this thread's window.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_events_and_letter_changes_count() {
        let volume = [12u32, DBT_DEVTYP_VOLUME, 0];
        let port = [12u32, 3, 0];
        assert!(concerns_drives(DBT_DEVICEARRIVAL, volume.as_ptr(), 0b100, 0b100), "a disc inserted");
        assert!(concerns_drives(DBT_DEVICEREMOVECOMPLETE, volume.as_ptr(), 0b100, 0b100));
        assert!(!concerns_drives(DBT_DEVICEARRIVAL, port.as_ptr(), 0b100, 0b100), "a serial port");
        assert!(concerns_drives(0x0007, std::ptr::null(), 0b100, 0b1100), "a letter appeared");
        assert!(!concerns_drives(0x0007, std::ptr::null(), 0b100, 0b100));
    }
}
