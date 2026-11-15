//! Tray icon (`Shell_NotifyIconW`) on its own thread with its own hidden window and message loop, so it works
//! independently of the UI event loop. Re-added when Explorer restarts ("TaskbarCreated").

use super::gdi::create_icon;
use super::util::wide;
use crate::windows::util::win32_error;
use crate::{TrayCallback, TrayEvent, TrayHandle, TraySpec};
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW,
    Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu, DestroyWindow,
    DispatchMessageW, GWLP_USERDATA, GetCursorPos, GetMessageW, GetWindowLongPtrW, HICON, MF_SEPARATOR, MF_STRING, MSG,
    PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, SetWindowLongPtrW,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_CLOSE,
    WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_OVERLAPPED,
};
use windows::core::{PCWSTR, w};

const WM_TRAY: u32 = WM_APP + 1;
const WM_SET_TOOLTIP: u32 = WM_APP + 2;
const CLASS_NAME: PCWSTR = w!("filemar-tray");

struct State {
    menu: Vec<(u32, String)>,
    icon: HICON,
    tooltip: Arc<Mutex<String>>,
    on_event: TrayCallback,
    taskbar_created: u32,
}

pub struct WindowsTray {
    hwnd: isize,
    tooltip: Arc<Mutex<String>>,
    thread: Option<JoinHandle<()>>,
}

impl TrayHandle for WindowsTray {
    fn set_tooltip(&self, tooltip: &str) {
        *self.tooltip.lock().unwrap() = tooltip.to_owned();
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_SET_TOOLTIP, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for WindowsTray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub fn create(spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
    let tooltip = Arc::new(Mutex::new(spec.tooltip.clone()));
    let (tx, rx) = mpsc::channel();
    let shared = tooltip.clone();
    let thread = std::thread::Builder::new().name("tray".into()).spawn(move || run(spec, shared, on_event, tx))?;
    match rx.recv() {
        Ok(Ok(hwnd)) => Ok(Box::new(WindowsTray { hwnd, tooltip, thread: Some(thread) })),
        Ok(Err(e)) => {
            let _ = thread.join();
            Err(e)
        }
        Err(_) => Err(io::Error::other(filemar_core::i18n::t("platform.tray_thread_ended"))),
    }
}

fn register_class() -> bool {
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: unsafe { GetModuleHandleW(None) }.unwrap_or_default().into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        unsafe { RegisterClassW(&class) != 0 }
    })
}

fn run(spec: TraySpec, tooltip: Arc<Mutex<String>>, on_event: TrayCallback, ready: mpsc::Sender<io::Result<isize>>) {
    if !register_class() {
        let _ = ready.send(Err(io::Error::last_os_error()));
        return;
    }
    let Some(icon) = create_icon(&spec.icon) else {
        let _ = ready.send(Err(io::Error::other(filemar_core::i18n::t("platform.tray_icon_cannot_created"))));
        return;
    };
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let state = State { menu: spec.menu, icon, tooltip, on_event, taskbar_created };
    // A hidden top-level window (not message-only): only those receive the "TaskbarCreated" broadcast.
    let hwnd = match unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), CLASS_NAME, w!(""), WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None)
    } {
        Ok(hwnd) => hwnd,
        Err(e) => {
            unsafe {
                let _ = DestroyIcon(icon);
            }
            let _ = ready.send(Err(win32_error(&e)));
            return;
        }
    };
    let state = Box::into_raw(Box::new(state));
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
    notify(hwnd, unsafe { &*state }, NIM_ADD);
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(unsafe { Box::from_raw(state) });
    unsafe {
        let _ = DestroyIcon(icon);
    }
}

fn notify(hwnd: HWND, state: &State, message: NOTIFY_ICON_MESSAGE) {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: state.icon,
        ..Default::default()
    };
    let tip = wide(state.tooltip.lock().unwrap().as_str());
    let len = tip.len().min(data.szTip.len() - 1);
    data.szTip[..len].copy_from_slice(&tip[..len]);
    unsafe {
        let _ = Shell_NotifyIconW(message, &data);
    }
}

fn show_menu(hwnd: HWND, state: &State) {
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    let labels: Vec<Vec<u16>> = state.menu.iter().map(|(_, label)| wide(label)).collect();
    for (index, label) in labels.iter().enumerate() {
        let result = if state.menu[index].1.is_empty() {
            unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }
        } else {
            unsafe { AppendMenuW(menu, MF_STRING, index + 1, PCWSTR(label.as_ptr())) }
        };
        let _ = result;
    }
    let mut pos = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pos);
        // Without this the menu does not close when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
    }
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
    let chosen = unsafe { TrackPopupMenu(menu, flags, pos.x, pos.y, None, hwnd, None) }.0 as usize;
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
    if let Some((id, _)) = chosen.checked_sub(1).and_then(|i| state.menu.get(i)) {
        (state.on_event)(TrayEvent::Menu(*id));
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const State;
    if let Some(state) = unsafe { ptr.as_ref() } {
        match msg {
            WM_TRAY => match lparam.0 as u32 {
                WM_LBUTTONUP => (state.on_event)(TrayEvent::Activate),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd, state),
                _ => {}
            },
            WM_SET_TOOLTIP => notify(hwnd, state, NIM_MODIFY),
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(hwnd);
            },
            WM_DESTROY => {
                notify(hwnd, state, NIM_DELETE);
                unsafe { PostQuitMessage(0) };
            }
            m if m == state.taskbar_created && m != 0 => notify(hwnd, state, NIM_ADD),
            _ => {}
        }
        if matches!(msg, WM_TRAY | WM_SET_TOOLTIP | WM_CLOSE | WM_DESTROY) {
            return LRESULT(0);
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Image;

    #[test]
    fn create_update_and_remove() {
        let icon = Image { width: 16, height: 16, rgba: [40, 120, 220, 255].repeat(256) };
        let spec = TraySpec { tooltip: "filemar test".into(), icon, menu: vec![(1, "Open".into()), (2, "".into())] };
        let tray = create(spec, Arc::new(|_| {})).unwrap();
        tray.set_tooltip("filemar test 2");
        drop(tray);
    }
}
