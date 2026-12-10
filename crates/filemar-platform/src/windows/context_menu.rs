//! Explorer's context menu for the selected files (`IContextMenu` from their folder's `IShellFolder`, or the
//! shell's default menu for items of several folders), shown on its own STA thread so the UI keeps rendering
//! while the menu is open.
//!
//! The thread owns a hidden window as the menu's owner: owner-drawn and lazily filled submenus ("Send to",
//! "Open with", ...) send their messages to it, and its window procedure forwards them to the handler's
//! `IContextMenu3::HandleMenuMsg2` / `IContextMenu2::HandleMenuMsg`.

use super::pidl::FolderItems;
use super::util::{Ole, ShellPath};
use crate::types::{ParentWindow, PhysicalPoint};
use crate::windows::util::{WinIo, win32_error};
use std::cell::RefCell;
use std::io;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI32, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{ERROR_CANCELLED, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::DataExchange::GetClipboardOwner;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::OleFlushClipboard;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::{
    CMF_EXTENDEDVERBS, CMF_NORMAL, CMIC_MASK_CONTROL_DOWN, CMIC_MASK_PTINVOKE, CMIC_MASK_SHIFT_DOWN,
    CMINVOKECOMMANDINFO, CMINVOKECOMMANDINFOEX, IContextMenu, IContextMenu2, IContextMenu3, SHCreateThreadRef,
    SHSetThreadRef,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, DispatchMessageW,
    GetWindowThreadProcessId, HMENU, MSG, MsgWaitForMultipleObjects, PM_REMOVE, PeekMessageW, PostMessageW,
    QS_ALLINPUT, RegisterClassW, SW_SHOWNORMAL, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
    TranslateMessage, WM_DRAWITEM, WM_INITMENUPOPUP, WM_MEASUREITEM, WM_MENUCHAR, WM_NULL, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_POPUP,
};
use windows::core::{IUnknown, Interface, PCSTR, PCWSTR, w};

const CLASS_NAME: PCWSTR = w!("filemar-menu-owner");
/// Command ids handed to the handler: `FIRST_ID + verb offset`; 0 means "nothing chosen".
const FIRST_ID: u32 = 1;
const LAST_ID: u32 = 0x7fff;
/// `CMIC_MASK_UNICODE` (= `SEE_MASK_UNICODE`): the `...W` fields of `CMINVOKECOMMANDINFOEX` are valid.
const CMIC_MASK_UNICODE: u32 = 0x4000;

/// The handler's message interface while its menu is open (per menu thread).
enum MenuMessages {
    V3(IContextMenu3),
    V2(IContextMenu2),
}

thread_local! {
    // Set while a menu is open on the UI thread; thread-local because its window procedure runs there.
    static MENU: RefCell<Option<MenuMessages>> = const { RefCell::new(None) };
}

/// Modifier keys at the moment the menu was requested (read on the UI thread, whose key state they are).
#[derive(Clone, Copy)]
struct Keys {
    shift: bool,
    ctrl: bool,
}

pub(super) fn show(paths: &[PathBuf], parent: Option<ParentWindow>, at: PhysicalPoint) -> io::Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    // SAFETY: no preconditions; the high bit of the result means "key down".
    let keys =
        unsafe { Keys { shift: GetKeyState(VK_SHIFT.0.into()) < 0, ctrl: GetKeyState(VK_CONTROL.0.into()) < 0 } };
    let paths = paths.to_vec();
    std::thread::Builder::new().name("context-menu".into()).spawn(move || {
        if let Err(e) = run(&paths, parent, at, keys) {
            crate::common::report(crate::PlatformFailure::SystemMenuFailed(e));
        }
    })?;
    Ok(())
}

fn register_class() -> bool {
    // Set by the first registration; a window class is registered once per process.
    static REGISTERED: OnceLock<bool> = OnceLock::new();
    *REGISTERED.get_or_init(|| {
        let class = WNDCLASSW {
            lpfnWndProc: Some(owner_proc),
            // SAFETY: the module handle of the running executable.
            hInstance: unsafe { GetModuleHandleW(None) }.unwrap_or_default().into(),
            lpszClassName: CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: the class structure is fully initialized and its strings are static.
        unsafe { RegisterClassW(&class) != 0 }
    })
}

/// Hidden owner window of the menu; destroyed on drop.
struct Owner(HWND);

impl Owner {
    fn new(at: PhysicalPoint) -> io::Result<Self> {
        if !register_class() {
            return Err(crate::PlatformError::ContextMenuUnavailable.into());
        }
        // A hidden top-level window (not message-only): it must be able to become the foreground window, else the
        // menu does not close when the user clicks elsewhere. A tool window gets no taskbar button.
        // SAFETY: the class is registered; all strings are static.
        let hwnd = unsafe {
            CreateWindowExW(WS_EX_TOOLWINDOW, CLASS_NAME, w!(""), WS_POPUP, at.x, at.y, 0, 0, None, None, None, None)
        }
        .io()?;
        Ok(Self(hwnd))
    }
}

impl Drop for Owner {
    fn drop(&mut self) {
        // SAFETY: the window was created by this thread and is destroyed once.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

/// Popup menu destroyed on drop.
struct Popup(HMENU);

impl Drop for Popup {
    fn drop(&mut self) {
        // SAFETY: the menu was created by `CreatePopupMenu` and is destroyed once.
        unsafe {
            let _ = DestroyMenu(self.0);
        }
    }
}

fn run(paths: &[PathBuf], parent: Option<ParentWindow>, at: PhysicalPoint, keys: Keys) -> io::Result<()> {
    // OLE, not just COM: verbs like "Copy" and "Cut" put the items on the OLE clipboard.
    let _ole = Ole::init()?;
    let items = FolderItems::new(paths)?;
    let owner = Owner::new(at)?;
    let menu: IContextMenu = items.context_menu(owner.0)?;
    // SAFETY: plain menu creation; owned by `Popup`.
    let popup = Popup(unsafe { CreatePopupMenu() }.io()?);
    let flags = CMF_NORMAL | if keys.shift { CMF_EXTENDEDVERBS } else { 0 };
    // SAFETY: valid menu handle and id range.
    unsafe { menu.QueryContextMenu(popup.0, 0, FIRST_ID, LAST_ID, flags) }.ok().io()?;
    let messages = match menu.cast::<IContextMenu3>() {
        Ok(menu3) => Some(MenuMessages::V3(menu3)),
        Err(_) => menu.cast::<IContextMenu2>().ok().map(MenuMessages::V2),
    };
    MENU.set(messages);
    // SAFETY: valid windows and menu of this thread. Without the foreground switch the menu does not close when
    // the user clicks elsewhere; the WM_NULL afterwards is the documented companion of that workaround.
    let chosen = unsafe {
        let _ = SetForegroundWindow(owner.0);
        let chosen = TrackPopupMenuEx(popup.0, (TPM_RETURNCMD | TPM_RIGHTBUTTON).0, at.x, at.y, owner.0, None);
        let _ = PostMessageW(Some(owner.0), WM_NULL, WPARAM(0), LPARAM(0));
        chosen.0 as u32
    };
    MENU.set(None);
    if chosen >= FIRST_ID {
        let thread_ref = ThreadRef::new();
        let invoked = invoke(&menu, chosen - FIRST_ID, paths, parent, at, keys);
        drop(menu);
        if let Some(thread_ref) = thread_ref {
            thread_ref.wait();
        }
        invoked?;
    }
    flush_clipboard();
    Ok(())
}

/// The longest the menu thread waits for verbs that are still working on it.
const VERB_TIME: Duration = Duration::from_secs(3600);

/// Keeps the menu thread – and its OLE apartment – alive while a verb still works on it: verbs that finish later
/// (packing a ZIP folder, a window of their own on this thread) take a reference through `SHGetThreadRef`, as they
/// do in Explorer; the thread hands out its reference, then waits for the verbs' ones, handling messages. Before,
/// the thread ended right after the command and `OleUninitialize` could cut such a verb off.
struct ThreadRef {
    /// The reference count `SHCreateThreadRef` keeps; it must outlive the reference object.
    count: *mut AtomicI32,
    object: Option<IUnknown>,
}

impl ThreadRef {
    fn new() -> Option<Self> {
        let count = Box::into_raw(Box::new(AtomicI32::new(0)));
        let mut object = None;
        // SAFETY: `count` stays valid while the object lives (freed in `wait` only once the count is zero); the
        // object is set as this thread's reference and taken back in `wait`.
        let made = unsafe {
            SHCreateThreadRef(AtomicI32::as_ptr(&*count), &mut object).and_then(|()| SHSetThreadRef(object.as_ref()))
        };
        if made.is_err() || object.is_none() {
            drop(object);
            // SAFETY: no object refers to the count any more (the creation failed or the object is gone).
            drop(unsafe { Box::from_raw(count) });
            return None;
        }
        Some(Self { count, object })
    }

    /// Gives the thread's own reference back and waits until no verb holds one (at most [`VERB_TIME`]).
    fn wait(mut self) {
        // SAFETY: clearing this thread's reference, set in `new` on this thread.
        let _ = unsafe { SHSetThreadRef(None) };
        self.object = None;
        // SAFETY: `count` is valid until freed below.
        let count = unsafe { &*self.count };
        let start = Instant::now();
        while count.load(Ordering::Acquire) > 0 && start.elapsed() < VERB_TIME {
            // SAFETY: waiting for and dispatching messages of this thread.
            unsafe {
                let _ = MsgWaitForMultipleObjects(None, false, 100, QS_ALLINPUT);
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        if count.load(Ordering::Acquire) == 0 {
            // SAFETY: the reference object is gone, nothing else uses the count.
            drop(unsafe { Box::from_raw(self.count) });
        }
        // Otherwise a verb still holds the object after an hour: its count is left allocated for it.
    }
}

fn invoke(
    menu: &IContextMenu,
    offset: u32,
    paths: &[PathBuf],
    parent: Option<ParentWindow>,
    at: PhysicalPoint,
    keys: Keys,
) -> io::Result<()> {
    let directory = paths[0].parent().map(ShellPath::new).transpose()?;
    let mut mask = CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE;
    if keys.ctrl {
        mask |= CMIC_MASK_CONTROL_DOWN;
    }
    if keys.shift {
        mask |= CMIC_MASK_SHIFT_DOWN;
    }
    // The verb is passed as MAKEINTRESOURCE(offset): an integer in the pointer fields.
    let info = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: mask,
        hwnd: super::shell::hwnd(parent),
        lpVerb: PCSTR(offset as usize as *const u8),
        lpVerbW: PCWSTR(offset as usize as *const u16),
        lpDirectoryW: directory.as_ref().map_or(PCWSTR::null(), |d| d.as_pcwstr()),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: POINT { x: at.x, y: at.y },
        ..Default::default()
    };
    // SAFETY: `info` is a valid CMINVOKECOMMANDINFOEX (its prefix is a CMINVOKECOMMANDINFO, `cbSize` tells the
    // handler which one it is); the directory string outlives the call.
    match unsafe { menu.InvokeCommand((&raw const info).cast::<CMINVOKECOMMANDINFO>()) } {
        Err(e) if e.code() != ERROR_CANCELLED.to_hresult() => Err(win32_error(&e)),
        _ => Ok(()),
    }
}

/// "Copy" / "Cut" put a data object of this thread on the OLE clipboard; it would die with the thread, so its
/// content is rendered onto the clipboard before the thread ends.
fn flush_clipboard() {
    // SAFETY: querying the clipboard owner and its thread has no preconditions; flushing is valid on an OLE
    // thread and only done when this thread owns the clipboard.
    unsafe {
        let Ok(owner) = GetClipboardOwner() else { return };
        if GetWindowThreadProcessId(owner, None) == GetCurrentThreadId() {
            let _ = OleFlushClipboard();
        }
    }
}

extern "system" fn owner_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if matches!(msg, WM_INITMENUPOPUP | WM_DRAWITEM | WM_MEASUREITEM | WM_MENUCHAR) {
        // Shared borrow: the handler may cause nested menu messages while it runs.
        let handled = MENU.with_borrow(|menu| match menu {
            Some(MenuMessages::V3(menu)) => {
                let mut result = LRESULT(0);
                // SAFETY: forwards the message unchanged; `result` is a valid out parameter.
                unsafe { menu.HandleMenuMsg2(msg, wparam, lparam, Some(&mut result)) }.ok().map(|()| result)
            }
            Some(MenuMessages::V2(menu)) => {
                // SAFETY: forwards the message unchanged.
                unsafe { menu.HandleMenuMsg(msg, wparam, lparam) }.ok().map(|()| LRESULT(0))
            }
            None => None,
        });
        if let Some(result) = handled {
            return result;
        }
    }
    // SAFETY: default handling of a message of this window.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}
