//! Windows preview handlers (`IPreviewHandler`, as in Explorer's preview pane) in a child window of a filemar
//! window. The handlers run on an own thread (single-threaded COM apartment with a message loop), started with
//! the first preview: starting a handler (prevhost.exe for out-of-process ones) or reading a large document never
//! blocks the UI thread, and a newer request replaces older ones that are still queued. Like Explorer, handlers are
//! started out of process first, so a crashing third-party handler cannot take filemar down.

use super::registry;
use super::util::{ensure_com, wide_path};
use crate::chrome::Repaint;
use crate::dnd::NativeWindow;
use crate::preview_host::{HostState, PixelRect, PreviewHost};
use raw_window_handle::RawWindowHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IPreviewHandler, IShellItem, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GWL_STYLE, GetMessageW, GetWindowLongPtrW, HWND_TOP, MSG,
    PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_USER, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS,
};
use windows::core::{GUID, Interface, PCWSTR, w};

/// The shell extension key of preview handlers.
const PREVIEW_HANDLER: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";
const STGM_READ: u32 = 0;
const STGM_SHARE_DENY_NONE: u32 = 0x40;
/// Posted to the preview thread when commands are waiting in its channel.
const WM_COMMANDS: u32 = WM_APP + 1;

/// The preview handler registered for `path`'s type: the extension, its ProgID, the system file associations of
/// the extension and of its perceived type (the order Explorer looks them up in).
pub fn handler_for(path: &Path) -> Option<GUID> {
    let ext = format!(".{}", path.extension()?.to_str()?.to_ascii_lowercase());
    let shellex = |class: &str| registry::classes_string(&format!(r"{class}\shellex\{PREVIEW_HANDLER}"), "");
    let clsid = shellex(&ext)
        .or_else(|| registry::classes_string(&ext, "").filter(|p| !p.is_empty()).and_then(|p| shellex(&p)))
        .or_else(|| shellex(&format!(r"SystemFileAssociations\{ext}")))
        .or_else(|| {
            let perceived = registry::classes_string(&ext, "PerceivedType")?;
            shellex(&format!(r"SystemFileAssociations\{perceived}"))
        })?;
    GUID::try_from(clsid.trim().trim_start_matches('{').trim_end_matches('}')).ok()
}

enum Cmd {
    Show { path: PathBuf, rect: PixelRect, generation: u64 },
    Move(PixelRect),
    Hide,
    Quit,
}

/// State shared with the preview thread: the request generation in the high bits, the [`HostState`] in the low byte.
fn pack(generation: u64, state: HostState) -> u64 {
    generation << 8 | state as u64
}

fn unpack_state(value: u64) -> HostState {
    match value & 0xff {
        1 => HostState::Loading,
        2 => HostState::Shown,
        3 => HostState::Failed,
        _ => HostState::Hidden,
    }
}

pub struct Host {
    parent: isize,
    repaint: Repaint,
    /// Channel and thread id of the preview thread, once started.
    thread: Option<(Sender<Cmd>, u32)>,
    state: Arc<AtomicU64>,
    generation: u64,
    shown: Option<(PathBuf, PixelRect)>,
}

impl Host {
    pub fn attach(window: NativeWindow, repaint: Repaint) -> Option<Host> {
        let RawWindowHandle::Win32(handle) = window.window else { return None };
        let state = Arc::new(AtomicU64::new(0));
        Some(Host { parent: handle.hwnd.get(), repaint, thread: None, state, generation: 0, shown: None })
    }

    fn send(&mut self, cmd: Cmd) {
        if self.thread.is_none() {
            self.thread = self.start();
        }
        let Some((tx, thread)) = &self.thread else { return };
        if tx.send(cmd).is_ok() {
            // SAFETY: posting a message without pointers to a thread that has a message queue.
            let _ = unsafe { PostThreadMessageW(*thread, WM_COMMANDS, WPARAM(0), LPARAM(0)) };
        }
    }

    fn start(&self) -> Option<(Sender<Cmd>, u32)> {
        let parent = HWND(self.parent as *mut _);
        // The renderer paints the whole window; without WS_CLIPCHILDREN it would paint over the preview.
        // SAFETY: reading and setting the style bits of filemar's own window.
        unsafe {
            let style = GetWindowLongPtrW(parent, GWL_STYLE);
            SetWindowLongPtrW(parent, GWL_STYLE, style | WS_CLIPCHILDREN.0 as isize);
        }
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = sync_channel(1);
        let (state, repaint, parent) = (self.state.clone(), self.repaint.clone(), self.parent);
        std::thread::Builder::new()
            .name("preview-handler".into())
            .spawn(move || run(parent, rx, ready_tx, state, repaint))
            .ok()?;
        Some((tx, ready_rx.recv().ok()?))
    }
}

impl PreviewHost for Host {
    fn show(&mut self, path: &Path, rect: PixelRect) {
        match &self.shown {
            Some((shown, r)) if shown == path => {
                if *r != rect {
                    self.shown = Some((path.to_path_buf(), rect));
                    self.send(Cmd::Move(rect));
                }
            }
            _ => {
                self.generation += 1;
                self.state.store(pack(self.generation, HostState::Loading), Ordering::Release);
                self.shown = Some((path.to_path_buf(), rect));
                self.send(Cmd::Show { path: path.to_path_buf(), rect, generation: self.generation });
            }
        }
    }

    fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.generation += 1;
            self.state.store(pack(self.generation, HostState::Hidden), Ordering::Release);
            self.send(Cmd::Hide);
        }
    }

    fn state(&self) -> HostState {
        let value = self.state.load(Ordering::Acquire);
        if value >> 8 == self.generation { unpack_state(value) } else { HostState::Loading }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.send(Cmd::Quit);
        }
    }
}

/// A loaded preview; the stream must live as long as the handler reads from it.
struct Loaded {
    handler: IPreviewHandler,
    _stream: Option<IStream>,
}

impl Drop for Loaded {
    fn drop(&mut self) {
        // SAFETY: a valid handler, unloaded once before it is released.
        let _ = unsafe { self.handler.Unload() };
    }
}

/// The preview thread: owns the child window and the handler, runs their message loop.
fn run(
    parent: isize,
    rx: Receiver<Cmd>,
    ready: std::sync::mpsc::SyncSender<u32>,
    state: Arc<AtomicU64>,
    repaint: Repaint,
) {
    ensure_com();
    let mut msg = MSG::default();
    // SAFETY: creates this thread's message queue before its id is handed out (PostThreadMessage needs it).
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
    }
    let parent = HWND(parent as *mut _);
    let style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
    // SAFETY: a plain STATIC child of filemar's window, destroyed by this thread before it ends.
    let Ok(host) = (unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            PCWSTR::null(),
            style,
            0,
            0,
            1,
            1,
            Some(parent),
            None,
            None,
            None,
        )
    }) else {
        return;
    };
    let mut current: Option<Loaded> = None;
    // SAFETY: the standard message loop of this thread.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        if msg.hwnd.is_invalid() && msg.message == WM_COMMANDS {
            let cmds: Vec<Cmd> = rx.try_iter().collect();
            if cmds.iter().any(|c| matches!(c, Cmd::Quit)) {
                break;
            }
            // Only the newest request to show a file matters.
            let last_show = cmds.iter().rposition(|c| matches!(c, Cmd::Show { .. }));
            for (i, cmd) in cmds.into_iter().enumerate() {
                match cmd {
                    Cmd::Show { .. } if Some(i) != last_show => {}
                    Cmd::Show { path, rect, generation } => {
                        // The old preview goes first (unloaded before the next handler starts).
                        drop(current.take());
                        place(host, rect);
                        current = load(&path, host, rect);
                        let done = if current.is_some() { HostState::Shown } else { HostState::Failed };
                        let loading = pack(generation, HostState::Loading);
                        let _ = state.compare_exchange(
                            loading,
                            pack(generation, done),
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                        // Some handlers take the keyboard focus; the list keeps it (arrow keys move on).
                        // SAFETY: the parent window shares this thread's input state (child window).
                        let _ = unsafe { SetFocus(Some(parent)) };
                        repaint();
                    }
                    Cmd::Move(rect) => {
                        place(host, rect);
                        if let Some(loaded) = &current {
                            // SAFETY: a valid handler and a rect that outlives the call.
                            let _ = unsafe { loaded.handler.SetRect(&client(rect)) };
                        }
                    }
                    Cmd::Hide => {
                        current = None;
                        // SAFETY: hiding this thread's own child window.
                        let _ = unsafe { ShowWindow(host, SW_HIDE) };
                    }
                    Cmd::Quit => {}
                }
            }
            continue;
        }
        // SAFETY: dispatching a message this thread received.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(current);
    // SAFETY: this thread created the window.
    let _ = unsafe { DestroyWindow(host) };
}

fn client(rect: PixelRect) -> RECT {
    RECT { left: 0, top: 0, right: rect.width.max(1), bottom: rect.height.max(1) }
}

fn place(host: HWND, rect: PixelRect) {
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: moving this thread's own child window.
    let _ = unsafe { SetWindowPos(host, Some(HWND_TOP), rect.x, rect.y, rect.width.max(1), rect.height.max(1), flags) };
}

/// Starts the handler for `path` in `host`; `None` when there is none or it fails.
fn load(path: &Path, host: HWND, rect: PixelRect) -> Option<Loaded> {
    let clsid = handler_for(path)?;
    // SAFETY: plain COM activation on this STA thread.
    let handler: IPreviewHandler = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }
        .or_else(|_| unsafe { CoCreateInstance(&clsid, None, CLSCTX_INPROC_SERVER) })
        .ok()?;
    let name = wide_path(path);
    let file = PCWSTR(name.as_ptr());
    let mut stream = None;
    // SAFETY: `name` is NUL-terminated and outlives the calls; the interfaces are valid COM references.
    unsafe {
        if let Ok(init) = handler.cast::<IInitializeWithFile>() {
            init.Initialize(file, STGM_READ).ok()?;
        } else if let Ok(init) = handler.cast::<IInitializeWithItem>() {
            let item: IShellItem = SHCreateItemFromParsingName(file, None).ok()?;
            init.Initialize(&item, STGM_READ).ok()?;
        } else if let Ok(init) = handler.cast::<IInitializeWithStream>() {
            let s = SHCreateStreamOnFileEx(file, STGM_READ | STGM_SHARE_DENY_NONE, 0, false, None).ok()?;
            init.Initialize(&s, STGM_READ).ok()?;
            stream = Some(s);
        } else {
            return None;
        }
    }
    let loaded = Loaded { handler, _stream: stream };
    // SAFETY: `host` is this thread's window; the rect outlives the call. On failure `Loaded` unloads the handler.
    unsafe {
        loaded.handler.SetWindow(host, &client(rect)).ok()?;
        loaded.handler.DoPreview().ok()?;
    }
    Some(loaded)
}
