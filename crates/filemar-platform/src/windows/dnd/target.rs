//! The window's `IDropTarget`: forwards files dragged from other applications (or other filemar windows) to the
//! app and answers the source with the app's last effect. Called by OLE on the window's (UI) thread.
//!
//! Also forwards to the shell's `IDropTargetHelper`, which draws Explorer's drag image over the window.

use super::{choose, data, from_dropeffect};
use crate::dnd::{DndCallback, DndEvent, DragKeys, DropPos};
use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use windows::Win32::Foundation::{E_INVALIDARG, HWND, POINT, POINTL};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject};
use windows::Win32::System::Ole::{
    DROPEFFECT, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, MK_ALT,
};
use windows::Win32::System::SystemServices::{MK_CONTROL, MK_SHIFT, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDropTargetHelper};
use windows::core::{Ref, Result, implement};

/// The external drag currently over the window (only drags that carry files).
struct Drag {
    paths: Arc<[PathBuf]>,
    pos: POINT,
    keys: DragKeys,
}

#[implement(IDropTarget)]
pub struct DropTarget {
    hwnd: HWND,
    events: DndCallback,
    answer: Arc<AtomicU32>,
    helper: Option<IDropTargetHelper>,
    drag: RefCell<Option<Drag>>,
}

impl DropTarget {
    pub fn new(hwnd: HWND, events: DndCallback, answer: Arc<AtomicU32>) -> Self {
        // SAFETY: plain COM object creation on an initialized (OLE) thread.
        let helper = unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok();
        Self { hwnd, events, answer, helper, drag: RefCell::new(None) }
    }

    /// Screen point to client coordinates (physical pixels: the process is per-monitor DPI aware).
    fn client(&self, screen: POINT) -> POINT {
        let mut point = screen;
        // SAFETY: `self.hwnd` is the registered window; `point` is a valid out parameter.
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut point);
        }
        point
    }

    fn over(&self, drag: &Drag) {
        let pos = self.client(drag.pos);
        (self.events)(DndEvent::Over { pos: drop_pos(pos), paths: drag.paths.clone(), keys: Some(drag.keys) });
    }

    /// The answer for the source, limited to what it allows; none while no file drag is over the window.
    fn effect(&self, allowed: DROPEFFECT) -> DROPEFFECT {
        if self.drag.borrow().is_none() {
            return DROPEFFECT_NONE;
        }
        choose(self.answer.load(Ordering::Relaxed), allowed)
    }
}

fn drop_pos(point: POINT) -> DropPos {
    DropPos { x: point.x as f32, y: point.y as f32, physical: true }
}

fn keys(state: MODIFIERKEYS_FLAGS) -> DragKeys {
    DragKeys { ctrl: state.0 & MK_CONTROL.0 != 0, shift: state.0 & MK_SHIFT.0 != 0, alt: state.0 & MK_ALT != 0 }
}

fn point(pt: &POINTL) -> POINT {
    POINT { x: pt.x, y: pt.y }
}

/// Reads the source's allowed effects and later writes the answer; rejects a null pointer.
fn allowed(effect: *mut DROPEFFECT) -> Result<DROPEFFECT> {
    // SAFETY: OLE passes a valid in/out pointer; a null one is rejected.
    unsafe { effect.as_ref() }.copied().ok_or_else(|| E_INVALIDARG.into())
}

fn answer(effect_out: *mut DROPEFFECT, effect: DROPEFFECT) {
    // SAFETY: checked non-null by `allowed` before every call.
    unsafe { *effect_out = effect };
}

impl IDropTarget_Impl for DropTarget_Impl {
    fn DragEnter(
        &self,
        data: Ref<IDataObject>,
        state: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect_out: *mut DROPEFFECT,
    ) -> Result<()> {
        let allowed = allowed(effect_out)?;
        let screen = point(pt);
        let paths = data.as_ref().and_then(data::paths);
        // A new drag: the app's answer for the previous one does not apply.
        self.answer.store(DROPEFFECT_NONE.0, Ordering::Relaxed);
        let drag = paths.map(|paths| Drag { paths: paths.into(), pos: screen, keys: keys(state) });
        if let Some(drag) = &drag {
            self.over(drag);
        }
        *self.drag.borrow_mut() = drag;
        let effect = self.effect(allowed);
        if let (Some(helper), Some(data)) = (&self.helper, data.as_ref()) {
            // SAFETY: valid window, data object and point for the duration of the call.
            let _ = unsafe { helper.DragEnter(self.hwnd, data, &screen, effect) };
        }
        answer(effect_out, effect);
        Ok(())
    }

    fn DragOver(&self, state: MODIFIERKEYS_FLAGS, pt: &POINTL, effect_out: *mut DROPEFFECT) -> Result<()> {
        let allowed = allowed(effect_out)?;
        let screen = point(pt);
        if let Some(drag) = self.drag.borrow_mut().as_mut() {
            let keys = keys(state);
            // OLE calls DragOver periodically even when nothing moves: only report changes.
            if drag.pos != screen || drag.keys != keys {
                drag.pos = screen;
                drag.keys = keys;
                self.over(drag);
            }
        }
        let effect = self.effect(allowed);
        if let Some(helper) = &self.helper {
            // SAFETY: valid point for the duration of the call.
            let _ = unsafe { helper.DragOver(&screen, effect) };
        }
        answer(effect_out, effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        if let Some(helper) = &self.helper {
            // SAFETY: no arguments; balances the helper's DragEnter.
            let _ = unsafe { helper.DragLeave() };
        }
        if self.drag.borrow_mut().take().is_some() {
            (self.events)(DndEvent::Leave);
        }
        Ok(())
    }

    fn Drop(
        &self,
        data: Ref<IDataObject>,
        _state: MODIFIERKEYS_FLAGS,
        pt: &POINTL,
        effect_out: *mut DROPEFFECT,
    ) -> Result<()> {
        let allowed = allowed(effect_out)?;
        let screen = point(pt);
        let effect = self.effect(allowed);
        let drag = self.drag.borrow_mut().take();
        if let (Some(helper), Some(data)) = (&self.helper, data.as_ref()) {
            // SAFETY: valid data object and point for the duration of the call.
            let _ = unsafe { helper.Drop(data, &screen, effect) };
        }
        let Some(drag) = drag else {
            answer(effect_out, DROPEFFECT_NONE);
            return Ok(());
        };
        if effect == DROPEFFECT_NONE {
            (self.events)(DndEvent::Leave);
            answer(effect_out, DROPEFFECT_NONE);
            return Ok(());
        }
        let pos = drop_pos(self.client(screen));
        (self.events)(DndEvent::Drop { pos, paths: drag.paths, effect: Some(from_dropeffect(effect)) });
        // filemar moves the files itself, later, in a background operation. Returning DROPEFFECT_MOVE would tell
        // a source that does an unoptimized move ("target copied, now I delete the originals") to delete the
        // files while (or before) filemar moves them. So a move is reported the way the shell's optimized move
        // protocol does it ("Handling Shell Data Transfer Scenarios", optimized move): `*pdwEffect` and
        // "Performed DropEffect" are DROPEFFECT_NONE, so no source deletes anything, and only
        // "Logical Performed DropEffect" says MOVE (sources use it for their UI, never for deleting).
        if effect == DROPEFFECT_MOVE {
            if let Some(data) = data.as_ref() {
                data::set_u32(data, data::PERFORMED, DROPEFFECT_NONE.0);
                data::set_u32(data, data::LOGICAL_PERFORMED, DROPEFFECT_MOVE.0);
            }
            answer(effect_out, DROPEFFECT_NONE);
        } else {
            answer(effect_out, effect);
        }
        Ok(())
    }
}
