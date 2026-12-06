//! Virtual files for a UI toolkit that is the window's drop target itself (GPUI): its `IDropTarget` only takes
//! file paths (`CF_HDROP`). [`accept_virtual_files`] puts a thin target in front of it: drags that carry virtual
//! files (Outlook attachments, files from a remote desktop session) reach the toolkit as a data object that offers
//! `CF_HDROP` with the files' future paths in a temporary folder; on the drop the files are written there first
//! (on a worker thread, the window keeps working), then the toolkit gets the drop with the files that were written
//! and handles them like files from Explorer. Every other drag goes to
//! the toolkit's target unchanged.

use super::data;
use super::virtual_files::{self, Virtual};
use crate::window::NativeWindow;
use crate::windows::hdrop::hdrop_global;
use crate::windows::util::WinIo;
use raw_window_handle::RawWindowHandle;
use std::cell::RefCell;
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{DV_E_FORMATETC, HANDLE, HWND, POINTL, RPC_S_CALLPENDING, S_OK};
use windows::Win32::System::Com::{
    COWAIT_DISPATCH_CALLS, COWAIT_DISPATCH_WINDOW_MESSAGES, CoWaitForMultipleHandles, FORMATETC, IAdviseSink,
    IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop, RevokeDragDrop,
};
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{GetPropW, IsWindow};
use windows::core::{AgileReference, BOOL, HRESULT, Interface, Ref, Result, implement, w};

/// Puts the virtual-file target in front of the drop target the toolkit registered for `window`. Call once per
/// window on its (UI) thread after the toolkit created it; returns whether it worked.
pub(crate) fn accept_virtual_files(window: NativeWindow) -> bool {
    let RawWindowHandle::Win32(handle) = window.window else { return false };
    let hwnd = HWND(handle.hwnd.get() as *mut _);
    // OLE keeps the registered target in this window property (since Windows 95; the only way to reach a target
    // registered by someone else).
    // SAFETY: `hwnd` is a live window of this thread; the property is either absent or OLE's `IDropTarget`.
    let raw = unsafe { GetPropW(hwnd, w!("OleDropTargetInterface")) };
    if raw.is_invalid() {
        return false;
    }
    // SAFETY: the property holds a valid `IDropTarget` pointer; `cloned` adds our own reference before OLE drops
    // its one in `RevokeDragDrop`.
    let Some(inner) = (unsafe { IDropTarget::from_raw_borrowed(&raw.0) }).cloned() else { return false };
    let target: IDropTarget = Wrapper { inner: inner.clone(), hwnd, drag: RefCell::new(None) }.into();
    // SAFETY: live window of this thread; OLE takes its own reference to `target`.
    unsafe {
        let _ = RevokeDragDrop(hwnd);
        if RegisterDragDrop(hwnd, &target).is_err() {
            // Put the toolkit's target back, so drops keep working without virtual files.
            let _ = RegisterDragDrop(hwnd, &inner);
            return false;
        }
    }
    true
}

/// A drag with virtual files: the original data object, the one the toolkit sees and where the files go.
struct VirtualDrag {
    original: IDataObject,
    offered: IDataObject,
    files: Virtual,
}

#[implement(IDropTarget)]
struct Wrapper {
    inner: IDropTarget,
    hwnd: HWND,
    drag: RefCell<Option<VirtualDrag>>,
}

impl IDropTarget_Impl for Wrapper_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let original = data.as_ref().cloned();
        let drag = original.filter(|d| data::paths(d).is_none()).and_then(|original| {
            let files = virtual_files::describe(&original)?;
            let offered: IDataObject = WithPaths { inner: original.clone(), paths: files.paths.clone() }.into();
            Some(VirtualDrag { original, offered, files })
        });
        let offered = drag.as_ref().map(|d| d.offered.clone());
        *self.drag.borrow_mut() = drag;
        // SAFETY: forwards OLE's arguments unchanged (or our data object in place of the original).
        unsafe {
            match &offered {
                Some(offered) => self.inner.DragEnter(offered, state, *pt, effect),
                None => self.inner.DragEnter(data.as_ref(), state, *pt, effect),
            }
        }
    }

    fn DragOver(&self, state: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: forwards OLE's arguments unchanged.
        unsafe { self.inner.DragOver(state, *pt, effect) }
    }

    fn DragLeave(&self) -> Result<()> {
        self.drag.borrow_mut().take();
        // SAFETY: no arguments.
        unsafe { self.inner.DragLeave() }
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect: *mut DROPEFFECT,
    ) -> Result<()> {
        let Some(drag) = self.drag.borrow_mut().take() else {
            // SAFETY: forwards OLE's arguments unchanged.
            return unsafe { self.inner.Drop(data.as_ref(), state, *pt, effect) };
        };
        // The files must exist before the toolkit hands their paths to the app; the window stays responsive.
        let written = write_in_background(&drag.original, &drag.files.dir);
        let unwritten = match written {
            Ok(failed) if failed.is_empty() => None,
            Ok(failed) => Some(crate::Unwritten::Files(failed)),
            Err(e) => Some(crate::Unwritten::All(e)),
        };
        if let Some(unwritten) = unwritten {
            let how = crate::Offered::Dropped;
            crate::common::report(crate::PlatformFailure::VirtualFilesNotWritten { how, unwritten });
        }
        // What was written still drops (one item the source cannot deliver does not cancel the others).
        let paths: Vec<_> = drag.files.paths.iter().filter(|p| p.symlink_metadata().is_ok()).cloned().collect();
        // SAFETY: plain query; the window may have been closed while the files were written.
        let window_alive = unsafe { IsWindow(Some(self.hwnd)) }.as_bool();
        if paths.is_empty() || !window_alive {
            // SAFETY: `effect` is OLE's valid out pointer; the toolkit's drag ends without a drop.
            unsafe {
                if !effect.is_null() {
                    *effect = DROPEFFECT_NONE;
                }
                return if window_alive { self.inner.DragLeave() } else { Ok(()) };
            }
        }
        let offered: IDataObject = WithPaths { inner: drag.original.clone(), paths }.into();
        // SAFETY: our data object in place of the original, the other arguments unchanged.
        unsafe { self.inner.Drop(&offered, state, *pt, effect) }
    }
}

/// Writes the virtual files on a worker thread while this (UI) thread keeps handling window messages and
/// incoming COM calls (writing them inside `Drop` froze the window for a large drop). The source's data object
/// reaches the worker as an agile reference. Returns the items that failed, or the error that stopped all.
fn write_in_background(original: &IDataObject, dir: &Path) -> io::Result<Vec<(PathBuf, io::Error)>> {
    let agile = AgileReference::new(original).io()?;
    let dir = dir.to_path_buf();
    let worker = std::thread::Builder::new().name("virtual-files".into()).spawn(move || {
        crate::windows::util::ensure_com();
        let data = agile.resolve().io()?;
        virtual_files::write(&data, &dir)
    })?;
    let thread = HANDLE(worker.as_raw_handle());
    let flags = (COWAIT_DISPATCH_WINDOW_MESSAGES.0 | COWAIT_DISPATCH_CALLS.0) as u32;
    // SAFETY: the thread handle stays valid until `join` below; the wait returns when the thread has ended.
    while let Err(e) = unsafe { CoWaitForMultipleHandles(flags, INFINITE, &[thread]) } {
        if e.code() != RPC_S_CALLPENDING {
            break; // `join` still waits for the end
        }
    }
    worker.join().unwrap_or_else(|_| Err(crate::PlatformError::DroppedFilesWriteCrashed.into()))
}

/// The source's data object plus `CF_HDROP` with the virtual files' future paths; everything else is the
/// source's (the shell's drag image helper reads its formats).
#[implement(IDataObject)]
struct WithPaths {
    inner: IDataObject,
    paths: Vec<std::path::PathBuf>,
}

fn is_hdrop(format: *const FORMATETC) -> bool {
    // SAFETY: OLE passes a valid pointer or null.
    unsafe { format.as_ref() }.is_some_and(|f| f.cfFormat == CF_HDROP.0 && f.tymed & TYMED_HGLOBAL.0 as u32 != 0)
}

impl IDataObject_Impl for WithPaths_Impl {
    fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
        if !is_hdrop(format) {
            // SAFETY: forwards the caller's pointer.
            return unsafe { self.inner.GetData(format) };
        }
        let global = hdrop_global(&self.paths).map_err(|_| windows::core::Error::from(DV_E_FORMATETC))?;
        Ok(STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: global },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        })
    }

    fn GetDataHere(&self, format: *const FORMATETC, medium: *mut STGMEDIUM) -> Result<()> {
        // SAFETY: forwards the caller's pointers.
        unsafe { self.inner.GetDataHere(format, medium) }
    }

    fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
        if is_hdrop(format) {
            return S_OK;
        }
        // SAFETY: forwards the caller's pointer.
        unsafe { self.inner.QueryGetData(format) }
    }

    fn GetCanonicalFormatEtc(&self, format_in: *const FORMATETC, format_out: *mut FORMATETC) -> HRESULT {
        // SAFETY: forwards the caller's pointers.
        unsafe { self.inner.GetCanonicalFormatEtc(format_in, format_out) }
    }

    fn SetData(&self, format: *const FORMATETC, medium: *const STGMEDIUM, release: BOOL) -> Result<()> {
        // SAFETY: forwards the caller's pointers.
        unsafe { self.inner.SetData(format, medium, release.as_bool()) }
    }

    fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
        // SAFETY: plain forward.
        unsafe { self.inner.EnumFormatEtc(direction) }
    }

    fn DAdvise(&self, format: *const FORMATETC, advf: u32, sink: Ref<IAdviseSink>) -> Result<u32> {
        // SAFETY: forwards the caller's arguments.
        unsafe { self.inner.DAdvise(format, advf, sink.as_ref()) }
    }

    fn DUnadvise(&self, connection: u32) -> Result<()> {
        // SAFETY: plain forward.
        unsafe { self.inner.DUnadvise(connection) }
    }

    fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
        // SAFETY: plain forward.
        unsafe { self.inner.EnumDAdvise() }
    }
}
