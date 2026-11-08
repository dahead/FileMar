//! Native drag & drop through OLE: dragging files out of filemar ([`source`]) and virtual files for GPUI's drop
//! target ([`wrap`]).

mod data;
mod source;
pub(super) mod virtual_files;
mod wrap;

pub use wrap::accept_virtual_files;

use crate::dnd::{DragEnded, DropEffect, DropEffects};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use windows::Win32::System::Ole::{DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE};

/// Drags files out without a drop target of ours (the UI toolkit is the window's drop target).
pub fn start_file_drag(paths: &[PathBuf], allowed: DropEffects, ended: DragEnded) -> io::Result<()> {
    static DRAGGING: std::sync::LazyLock<Arc<AtomicBool>> = std::sync::LazyLock::new(Default::default);
    source::start(paths, allowed_mask(allowed), &DRAGGING, &ended)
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

/// A `CF_HDROP` memory block listing `paths` (the caller or the receiver of the medium frees it).
fn hdrop_global(paths: &[PathBuf]) -> io::Result<windows::Win32::Foundation::HGLOBAL> {
    super::clipboard::global_from(&super::clipboard::hdrop_bytes(paths))
}
