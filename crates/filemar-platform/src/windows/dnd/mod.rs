//! Native drag & drop through OLE: the window's `IDropTarget` ([`target`]) and dragging files out of the window
//! ([`source`]).
//!
//! winit registers its own drop target (no position, no modifier keys, always copies); [`attach`] replaces it.

mod data;
mod source;
mod target;
pub(super) mod virtual_files;
mod wrap;

pub use wrap::accept_virtual_files;

use crate::dnd::{DndCallback, DndWindow, DropEffect, DropEffects, NativeWindow};
use raw_window_handle::RawWindowHandle;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget, RegisterDragDrop,
    RevokeDragDrop,
};

/// Drag & drop connection of one window (lives on the UI thread).
struct WindowsDnd {
    hwnd: HWND,
    /// The app's last answer as a `DROPEFFECT` value, read by the drop target.
    answer: Arc<AtomicU32>,
    events: DndCallback,
    /// A drag started by [`DndWindow::start_drag`] is running.
    dragging: Arc<AtomicBool>,
}

/// Replaces winit's drop target of `window` with ours. Must run on the window's (UI) thread, which winit has
/// already initialized for OLE.
pub fn attach(window: NativeWindow, events: DndCallback) -> Option<Box<dyn DndWindow>> {
    let RawWindowHandle::Win32(handle) = window.window else { return None };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    let answer = Arc::new(AtomicU32::new(DROPEFFECT_NONE.0));
    let target: IDropTarget = target::DropTarget::new(hwnd, events.clone(), answer.clone()).into();
    // SAFETY: `hwnd` is a live window of this thread; revoking a window without a registered target only fails.
    unsafe {
        let _ = RevokeDragDrop(hwnd);
    }
    // SAFETY: as above; OLE keeps its own reference to `target` until `RevokeDragDrop`.
    if let Err(e) = unsafe { RegisterDragDrop(hwnd, &target) } {
        eprintln!("drag & drop: cannot register the drop target: {e}");
        return None;
    }
    Some(Box::new(WindowsDnd { hwnd, answer, events, dragging: Arc::new(AtomicBool::new(false)) }))
}

/// Drags files out without a drop target of ours (the UI toolkit is the window's drop target).
pub fn start_file_drag(paths: &[PathBuf], allowed: DropEffects, ended: DndCallback) -> io::Result<()> {
    static DRAGGING: std::sync::LazyLock<Arc<AtomicBool>> = std::sync::LazyLock::new(Default::default);
    source::start(paths, allowed_mask(allowed), &DRAGGING, &ended)
}

impl DndWindow for WindowsDnd {
    fn set_drop_effect(&self, effect: DropEffect) {
        self.answer.store(to_dropeffect(effect).0, Ordering::Relaxed);
    }

    fn start_drag(&self, paths: &[PathBuf], allowed: DropEffects) -> io::Result<()> {
        source::start(paths, allowed_mask(allowed), &self.dragging, &self.events)
    }
}

impl Drop for WindowsDnd {
    fn drop(&mut self) {
        // SAFETY: revoking is valid for any window handle; it fails harmlessly if the window is already gone.
        unsafe {
            let _ = RevokeDragDrop(self.hwnd);
        }
    }
}

fn to_dropeffect(effect: DropEffect) -> DROPEFFECT {
    match effect {
        DropEffect::None => DROPEFFECT_NONE,
        DropEffect::Copy => DROPEFFECT_COPY,
        DropEffect::Move => DROPEFFECT_MOVE,
        DropEffect::Link => DROPEFFECT_LINK,
    }
}

/// The effect a `DROPEFFECT` value stands for; with several bits set, move wins over copy over link.
fn from_dropeffect(effect: DROPEFFECT) -> DropEffect {
    if effect.0 & DROPEFFECT_MOVE.0 != 0 {
        DropEffect::Move
    } else if effect.0 & DROPEFFECT_COPY.0 != 0 {
        DropEffect::Copy
    } else if effect.0 & DROPEFFECT_LINK.0 != 0 {
        DropEffect::Link
    } else {
        DropEffect::None
    }
}

fn allowed_mask(allowed: DropEffects) -> DROPEFFECT {
    let mut mask = DROPEFFECT_NONE.0;
    for (on, bit) in
        [(allowed.copy, DROPEFFECT_COPY), (allowed.move_, DROPEFFECT_MOVE), (allowed.link, DROPEFFECT_LINK)]
    {
        if on {
            mask |= bit.0;
        }
    }
    DROPEFFECT(mask)
}

/// The effect to answer the source with: the app's `answer` if the source allows it, otherwise another allowed
/// one of copy / move, otherwise none.
fn choose(answer: u32, allowed: DROPEFFECT) -> DROPEFFECT {
    if answer == DROPEFFECT_NONE.0 {
        return DROPEFFECT_NONE;
    }
    if answer & allowed.0 != 0 {
        return DROPEFFECT(answer & allowed.0);
    }
    [DROPEFFECT_COPY, DROPEFFECT_MOVE].into_iter().find(|e| e.0 & allowed.0 != 0).unwrap_or(DROPEFFECT_NONE)
}

/// A `CF_HDROP` memory block listing `paths` (the caller or the receiver of the medium frees it).
fn hdrop_global(paths: &[PathBuf]) -> io::Result<windows::Win32::Foundation::HGLOBAL> {
    super::clipboard::global_from(&super::clipboard::hdrop_bytes(paths))
}
