//! Tray icon (`Shell_NotifyIconW`) on its own thread with its own hidden window and message loop, so it works
//! independently of the UI event loop. Re-added when Explorer restarts ("TaskbarCreated").

use super::gdi::create_icon;
use super::util::WideString;
use crate::types::TrayCallback;
use crate::types::{TrayEvent, TrayHandle, TrayItem, TraySpec};
use crate::windows::util::win32_error;
use std::io;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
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
    menu: Vec<TrayItem>,
    icon: HICON,
    tooltip: Arc<Mutex<String>>,
    on_event: TrayCallback,
    taskbar_created: u32,
}

pub(crate) struct WindowsTray {
    hwnd: isize,
    tooltip: Arc<Mutex<String>>,
    thread: Option<JoinHandle<()>>,
}

impl TrayHandle for WindowsTray {
    fn set_tooltip(&self, tooltip: &str) {
        *self.tooltip.lock().unwrap_or_else(PoisonError::into_inner) = tooltip.to_owned();
        // SAFETY: posting to a window handle passes no memory; a window that is already gone only makes the call fail.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_SET_TOOLTIP, WPARAM(0), LPARAM(0));
        }
    }
}

impl Drop for WindowsTray {
    fn drop(&mut self) {
        // SAFETY: posting to a window handle passes no memory; a window that is already gone only makes the call fail.
        unsafe {
            let _ = PostMessageW(Some(HWND(self.hwnd as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn create(spec: TraySpec, on_event: TrayCallback) -> io::Result<Box<dyn TrayHandle>> {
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
        Err(_) => Err(crate::PlatformError::TrayThreadEnded.into()),
    }
}

fn register_class() -> bool {
    // Set by the first registration; a window class is registered once per process.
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

fn run(spec: TraySpec, tooltip: Arc<Mutex<String>>, on_event: TrayCallback, ready: mpsc::Sender<io::Result<isize>>) {
    if !register_class() {
        let _ = ready.send(Err(io::Error::last_os_error()));
        return;
    }
    let Some(icon) = create_icon(&spec.icon) else {
        let _ = ready.send(Err(crate::PlatformError::TrayIconFailed.into()));
        return;
    };
    // SAFETY: the name is a static NUL-terminated string.
    let taskbar_created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    let state = State { menu: spec.menu, icon, tooltip, on_event, taskbar_created };
    // A hidden top-level window (not message-only): only those receive the "TaskbarCreated" broadcast.
    // SAFETY: the class is registered, all strings are static and the window lives as long as this thread.
    let hwnd = match unsafe {
        CreateWindowExW(WINDOW_EX_STYLE(0), CLASS_NAME, w!(""), WS_OVERLAPPED, 0, 0, 0, 0, None, None, None, None)
    } {
        Ok(hwnd) => hwnd,
        Err(e) => {
            // SAFETY: the icon was created above and nothing shows it yet.
            unsafe {
                let _ = DestroyIcon(icon);
            }
            let _ = ready.send(Err(win32_error(&e)));
            return;
        }
    };
    let state = Box::into_raw(Box::new(state));
    // SAFETY: the window was just created by this thread; the state stays allocated until the message loop has ended.
    unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize) };
    // SAFETY: the pointer comes from `Box::into_raw` above and is freed only after the message loop.
    notify(hwnd, unsafe { &*state }, NIM_ADD);
    let _ = ready.send(Ok(hwnd.0 as isize));
    let mut msg = MSG::default();
    // SAFETY: the standard message loop of this thread.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        // SAFETY: dispatching a message this thread received.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    // SAFETY: the pointer comes from `Box::into_raw` above; the window is destroyed, so the window procedure no longer
    // reads it.
    drop(unsafe { Box::from_raw(state) });
    // SAFETY: the tray icon was removed on `WM_DESTROY`, so nothing shows the icon any more.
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
    let tip: Vec<u16> = state.tooltip.lock().unwrap_or_else(PoisonError::into_inner).encode_utf16().collect();
    let len = tip.len().min(data.szTip.len() - 1);
    data.szTip[..len].copy_from_slice(&tip[..len]);
    // SAFETY: the structure has its size set, and the tooltip ends with a NUL inside its fixed buffer.
    unsafe {
        let _ = Shell_NotifyIconW(message, &data);
    }
}

fn show_menu(hwnd: HWND, state: &State) {
    // SAFETY: creates a menu, destroyed again below; no memory is passed in.
    let Ok(menu) = (unsafe { CreatePopupMenu() }) else { return };
    for (index, item) in state.menu.iter().enumerate() {
        let _ = match item {
            // SAFETY: the menu was created above; a separator has no text.
            TrayItem::Separator => unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) },
            TrayItem::Entry { label, .. } => {
                let Ok(label) = WideString::new(label) else { continue };
                // SAFETY: `label` is a `WideString`; the menu copies the text.
                unsafe { AppendMenuW(menu, MF_STRING, index + 1, label.as_pcwstr()) }
            }
        };
    }
    let mut pos = POINT::default();
    // SAFETY: `pos` is a valid out value, and the window belongs to this thread.
    unsafe {
        let _ = GetCursorPos(&mut pos);
        // Without this the menu does not close when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
    }
    let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
    // SAFETY: the menu and the window are alive; the call returns when the menu has closed.
    let chosen = unsafe { TrackPopupMenu(menu, flags, pos.x, pos.y, None, hwnd, None) }.0 as usize;
    // SAFETY: the window belongs to this thread, and the menu is no longer shown.
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
    if let Some(TrayItem::Entry { id, .. }) = chosen.checked_sub(1).and_then(|i| state.menu.get(i)) {
        (state.on_event)(TrayEvent::Menu(*id));
    }
}

extern "system" fn window_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: reads the user data of the window this procedure was called for.
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const State;
    // SAFETY: the user data is null or the state `run` stored, which lives until the message loop has ended.
    if let Some(state) = unsafe { ptr.as_ref() } {
        match msg {
            WM_TRAY => match lparam.0 as u32 {
                WM_LBUTTONUP => (state.on_event)(TrayEvent::Activate),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd, state),
                _ => {}
            },
            WM_SET_TOOLTIP => notify(hwnd, state, NIM_MODIFY),
            // SAFETY: the window procedure runs on the thread that owns the window.
            WM_CLOSE => unsafe {
                let _ = DestroyWindow(hwnd);
            },
            WM_DESTROY => {
                notify(hwnd, state, NIM_DELETE);
                // SAFETY: ends the message loop of this thread.
                unsafe { PostQuitMessage(0) };
            }
            m if m == state.taskbar_created && m != 0 => notify(hwnd, state, NIM_ADD),
            _ => {}
        }
        if matches!(msg, WM_TRAY | WM_SET_TOOLTIP | WM_CLOSE | WM_DESTROY) {
            return LRESULT(0);
        }
    }
    // SAFETY: forwards the unchanged arguments of this window procedure.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
