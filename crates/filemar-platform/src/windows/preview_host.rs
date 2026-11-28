//! Windows preview handlers (`IPreviewHandler`, as in Explorer's preview pane) in a child window of a filemar
//! window. The host window belongs to the UI thread (which places and hides it); the handlers are driven from an
//! own thread (single-threaded COM apartment with a message loop, no windows of its own), started with the first
//! preview: starting a handler or reading a large document never blocks the UI thread, and a newer request
//! replaces older ones that are still queued. A child window of another thread of filemar would tie both threads'
//! input together (closing the window or a focus change would wait for a loading handler). Like Explorer, handlers
//! run only out of process (prevhost.exe), so a crashing third-party handler cannot take filemar down.

use super::registry;
use super::util::{ensure_com, wide_shell};
use crate::preview_host::{HostState, NativePreview, PixelRect};
use crate::window::{NativeWindow, Repaint};
use filemar_fs::path::LocalPath;
use raw_window_handle::RawWindowHandle;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IStream};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus};
use windows::Win32::UI::Shell::PropertiesSystem::{IInitializeWithFile, IInitializeWithStream};
use windows::Win32::UI::Shell::{
    IInitializeWithItem, IPreviewHandler, IShellItem, SHCreateItemFromParsingName, SHCreateStreamOnFileEx,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, GWL_STYLE, GetMessageW, GetWindowLongPtrW, HWND_TOP, IsChild,
    MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SW_HIDE, SWP_NOACTIVATE, SWP_SHOWWINDOW, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_APP, WM_USER, WS_CHILD, WS_CLIPCHILDREN,
    WS_CLIPSIBLINGS,
};
use windows::core::{GUID, Interface, PCWSTR, w};

/// The shell extension key of preview handlers.
const PREVIEW_HANDLER: &str = "{8895b1c6-b41f-4c1c-a562-0d564250836f}";
const STGM_READ: u32 = 0;
const STGM_SHARE_DENY_NONE: u32 = 0x40;
/// Posted to the preview thread when commands are waiting in its channel (it wakes the thread; the channel is read
/// before every wait, so a post lost in a modal loop loses no command).
const WM_COMMANDS: u32 = WM_APP + 1;

/// The preview handler registered for `path`'s type: the extension, its ProgID, the system file associations of
/// the extension and of its perceived type (the order Explorer looks them up in).
pub(crate) fn handler_for(path: &Path) -> Option<GUID> {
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

/// The preview thread, once started: its channel and thread id, and the host window (the UI thread's).
struct Started {
    tx: Sender<Cmd>,
    thread: u32,
    host: HWND,
}

pub(super) struct Host {
    parent: isize,
    repaint: Repaint,
    started: Option<Started>,
    state: Arc<AtomicU64>,
    /// Set by the preview thread when a handler was loaded: the UI thread takes the keyboard focus back.
    refocus: Arc<AtomicBool>,
    generation: u64,
    shown: Option<(PathBuf, PixelRect)>,
}

impl Host {
    pub(super) fn attach(window: NativeWindow, repaint: Repaint) -> Option<Host> {
        let RawWindowHandle::Win32(handle) = window.window else { return None };
        let (state, refocus) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        Some(Host { parent: handle.hwnd.get(), repaint, started: None, state, refocus, generation: 0, shown: None })
    }

    /// The host window, starting the preview thread first if needed.
    fn host(&mut self) -> Option<HWND> {
        if self.started.is_none() {
            self.started = self.start();
        }
        self.started.as_ref().map(|s| s.host)
    }

    fn send(&mut self, cmd: Cmd) {
        let Some(started) = &self.started else { return };
        if started.tx.send(cmd).is_ok() {
            // SAFETY: posting a message without pointers to a thread that has a message queue.
            let _ = unsafe { PostThreadMessageW(started.thread, WM_COMMANDS, WPARAM(0), LPARAM(0)) };
        }
    }

    /// Creates the host window (a child of filemar's window, on this UI thread) and the preview thread.
    fn start(&self) -> Option<Started> {
        let parent = HWND(self.parent as *mut _);
        // The renderer paints the whole window; without WS_CLIPCHILDREN it would paint over the preview.
        // SAFETY: reading and setting the style bits of filemar's own window.
        unsafe {
            let style = GetWindowLongPtrW(parent, GWL_STYLE);
            SetWindowLongPtrW(parent, GWL_STYLE, style | WS_CLIPCHILDREN.0 as isize);
        }
        let style = WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS;
        // SAFETY: a plain STATIC child of filemar's window, destroyed in `drop` (or with its parent).
        let host = unsafe {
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
        }
        .ok()?;
        let (tx, rx) = channel();
        let (ready_tx, ready_rx) = sync_channel(1);
        let (state, refocus, repaint) = (self.state.clone(), self.refocus.clone(), self.repaint.clone());
        let host_raw = host.0 as isize;
        let spawned = std::thread::Builder::new()
            .name("preview-handler".into())
            .spawn(move || run(HWND(host_raw as *mut _), rx, ready_tx, state, refocus, repaint));
        match spawned.ok().and_then(|_| ready_rx.recv().ok()) {
            Some(thread) => Some(Started { tx, thread, host }),
            None => {
                // SAFETY: this thread created the window.
                let _ = unsafe { DestroyWindow(host) };
                None
            }
        }
    }
}

impl NativePreview for Host {
    fn show(&mut self, path: &LocalPath, rect: PixelRect) {
        match &self.shown {
            Some((shown, r)) if shown.as_path() == path.as_path() => {
                if *r != rect {
                    self.shown = Some((path.to_path_buf(), rect));
                    if let Some(started) = &self.started {
                        place(started.host, rect);
                    }
                    self.send(Cmd::Move(rect));
                }
            }
            _ => {
                let Some(host) = self.host() else { return };
                self.generation += 1;
                self.state.store(pack(self.generation, HostState::Loading), Ordering::Release);
                self.shown = Some((path.to_path_buf(), rect));
                place(host, rect);
                self.send(Cmd::Show { path: path.to_path_buf(), rect, generation: self.generation });
            }
        }
    }

    fn hide(&mut self) {
        if self.shown.take().is_some() {
            self.generation += 1;
            self.state.store(pack(self.generation, HostState::Hidden), Ordering::Release);
            if let Some(started) = &self.started {
                // SAFETY: hiding this thread's own child window.
                let _ = unsafe { ShowWindow(started.host, SW_HIDE) };
            }
            self.send(Cmd::Hide);
        }
    }

    fn state(&self) -> HostState {
        if self.refocus.swap(false, Ordering::AcqRel)
            && let Some(started) = &self.started
        {
            // Some handlers take the keyboard focus (their window in prevhost.exe shares this thread's input
            // state); the list keeps it, so arrow keys move on.
            // SAFETY: plain focus queries and a focus change to filemar's own window, on its thread.
            unsafe {
                let focus = GetFocus();
                if focus == started.host || IsChild(started.host, focus).as_bool() {
                    let _ = SetFocus(Some(HWND(self.parent as *mut _)));
                }
            }
        }
        let value = self.state.load(Ordering::Acquire);
        if value >> 8 == self.generation { unpack_state(value) } else { HostState::Loading }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.send(Cmd::Quit);
        if let Some(started) = &self.started {
            // SAFETY: this thread created the window (gone already when its parent was closed: then a no-op).
            let _ = unsafe { DestroyWindow(started.host) };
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

/// The preview thread: owns the handler (in the UI thread's `host` window) and runs this apartment's message loop.
fn run(
    host: HWND,
    rx: Receiver<Cmd>,
    ready: std::sync::mpsc::SyncSender<u32>,
    state: Arc<AtomicU64>,
    refocus: Arc<AtomicBool>,
    repaint: Repaint,
) {
    ensure_com();
    let mut msg = MSG::default();
    // SAFETY: creates this thread's message queue before its id is handed out (PostThreadMessage needs it).
    unsafe {
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        let _ = ready.send(GetCurrentThreadId());
    }
    let mut current: Option<Loaded> = None;
    loop {
        // The channel is read before every wait, not only on `WM_COMMANDS`: a thread message is lost while the
        // thread runs a modal loop (a handler's dialog, a COM call's wait inside `load`), but its commands were
        // sent before it was posted and are still here.
        let cmds: Vec<Cmd> = rx.try_iter().collect();
        if !cmds.is_empty() {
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
                        current = load(&path, host, rect);
                        let done = if current.is_some() { HostState::Shown } else { HostState::Failed };
                        let loading = pack(generation, HostState::Loading);
                        let _ = state.compare_exchange(
                            loading,
                            pack(generation, done),
                            Ordering::AcqRel,
                            Ordering::Acquire,
                        );
                        refocus.store(current.is_some(), Ordering::Release);
                        repaint();
                    }
                    Cmd::Move(rect) => {
                        if let Some(loaded) = &current {
                            // SAFETY: a valid handler and a rect that outlives the call.
                            let _ = unsafe { loaded.handler.SetRect(&client(rect)) };
                        }
                    }
                    Cmd::Hide => current = None,
                    Cmd::Quit => {}
                }
            }
            continue; // commands sent while these ran
        }
        // SAFETY: the standard message loop of this thread.
        if !unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
            break;
        }
        if msg.hwnd.is_invalid() && msg.message == WM_COMMANDS {
            continue;
        }
        // SAFETY: dispatching a message this thread received (COM's own windows).
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    drop(current);
}

fn client(rect: PixelRect) -> RECT {
    RECT { left: 0, top: 0, right: rect.width.max(1), bottom: rect.height.max(1) }
}

fn place(host: HWND, rect: PixelRect) {
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // SAFETY: moving the UI thread's own child window, from the UI thread.
    let _ = unsafe { SetWindowPos(host, Some(HWND_TOP), rect.x, rect.y, rect.width.max(1), rect.height.max(1), flags) };
}

/// Starts the handler for `path` in `host`; `None` when there is none, it fails or it cannot run out of process
/// (loaded into filemar, a handler's crash or hang would be filemar's).
fn load(path: &Path, host: HWND, rect: PixelRect) -> Option<Loaded> {
    let clsid = handler_for(path)?;
    // SAFETY: plain COM activation on this STA thread.
    let handler: IPreviewHandler = unsafe { CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER) }.ok()?;
    let name = wide_shell(path);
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
    // SAFETY: `host` is a live window (the UI thread's; the handler's own window lives in prevhost.exe); the rect
    // outlives the call. On failure `Loaded` unloads the handler.
    unsafe {
        loaded.handler.SetWindow(host, &client(rect)).ok()?;
        loaded.handler.DoPreview().ok()?;
    }
    Some(loaded)
}
