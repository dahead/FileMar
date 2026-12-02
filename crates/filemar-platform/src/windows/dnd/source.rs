//! Dragging files out of a filemar window: `SHDoDragDrop` with Explorer's own data object for the items, so
//! every target understands it and the shell draws the drag image.
//!
//! Threading: `DoDragDrop` runs a modal loop until the drop. On the UI thread that loop would stop GPUI's event
//! handling (we are called from inside it, so the events only queue up) and filemar would freeze while
//! dragging – and its own windows are drop targets during the drag. So the drag runs on its own STA thread
//! (`OleInitialize`). OLE's drag loop captures the mouse (`SetCapture`) and watches the button state of its
//! thread; capture and key state belong to a thread's input queue, and the button went down on the UI thread.
//! `AttachThreadInput` lets the drag thread share the UI thread's input state for the drag, so the capture works
//! and the release of the button is seen. Drop targets in other threads or processes (including filemar's own
//! windows) are called by OLE through COM, which the UI thread's message loop serves as usual.
//!
//! filemar never deletes anything after the drag: for a move the target has moved the files (optimized move) or
//! it is a target that expects the source to delete – filemar does not, it only refreshes.

use super::super::pidl::FolderItems;
use super::super::util::Ole;
use super::data;
use super::effect::from_dropeffect;
use crate::dnd::{DragEnded, DropEffect};
use crate::windows::util::WinIo;
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{DROPEFFECT, IDropSource};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Shell::SHDoDragDrop;

/// Starts the drag on its own thread; `ended` follows.
pub(super) fn start(
    paths: &[PathBuf],
    allowed: DROPEFFECT,
    dragging: &Arc<AtomicBool>,
    ended: &DragEnded,
) -> io::Result<()> {
    if paths.is_empty() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, filemar_i18n::t("platform.nothing_to_drag")));
    }
    if dragging.swap(true, Ordering::AcqRel) {
        return Err(io::Error::new(io::ErrorKind::ResourceBusy, filemar_i18n::t("platform.drag_running")));
    }
    // SAFETY: no preconditions.
    let ui_thread = unsafe { GetCurrentThreadId() };
    let paths = paths.to_vec();
    let (flag, ended) = (dragging.clone(), ended.clone());
    let spawned = std::thread::Builder::new().name("drag-source".into()).spawn(move || {
        let effect = run(&paths, allowed, ui_thread).unwrap_or_else(|e| {
            crate::common::report(filemar_i18n::tf!("common.files_cannot_dragged_other", e));
            DropEffect::None
        });
        flag.store(false, Ordering::Release);
        ended(effect);
    });
    if let Err(e) = spawned {
        dragging.store(false, Ordering::Release);
        return Err(e);
    }
    Ok(())
}

/// This thread's input state attached to another thread's until dropped.
struct AttachedInput {
    this: u32,
    to: u32,
}

impl AttachedInput {
    fn new(to: u32) -> Option<Self> {
        // SAFETY: no preconditions; both threads exist (the UI thread outlives the drag) and have message queues
        // (`OleInitialize` created one here).
        let this = unsafe { GetCurrentThreadId() };
        (this != to && unsafe { AttachThreadInput(this, to, true) }.as_bool()).then_some(Self { this, to })
    }
}

impl Drop for AttachedInput {
    fn drop(&mut self) {
        // SAFETY: detaches exactly the attachment made in `new`.
        unsafe {
            let _ = AttachThreadInput(self.this, self.to, false);
        }
    }
}

fn run(paths: &[PathBuf], allowed: DROPEFFECT, ui_thread: u32) -> io::Result<DropEffect> {
    let _ole = Ole::init()?;
    let items = FolderItems::new(paths)?;
    let data: IDataObject = items.data_object(HWND::default())?;
    let returned = {
        let _input = AttachedInput::new(ui_thread);
        // SAFETY: `data` is a valid data object of this apartment; `None` makes the shell use its default drop
        // source (Esc cancels, releasing the button drops) and draw the drag image.
        unsafe { SHDoDragDrop(None, &data, None::<&IDropSource>, allowed) }.io()?
    };
    // An optimized move returns DROPEFFECT_NONE; the logical effect still says what the user did.
    let logical = data::get_u32(&data, data::LOGICAL_PERFORMED).filter(|&e| e != 0);
    Ok(from_dropeffect(logical.map_or(returned, DROPEFFECT)))
}
