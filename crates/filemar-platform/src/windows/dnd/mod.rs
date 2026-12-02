//! Native drag & drop through OLE: dragging files out of filemar ([`source`]) and virtual files for GPUI's drop
//! target ([`wrap`]).

mod data;
mod effect;
mod source;
pub(super) mod virtual_files;
mod wrap;

pub(super) use wrap::accept_virtual_files;

use crate::dnd::{DragEnded, DropEffects};
use std::io;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// Drags files out without a drop target of ours (the UI toolkit is the window's drop target).
pub(super) fn start_file_drag(paths: &[PathBuf], allowed: DropEffects, ended: DragEnded) -> io::Result<()> {
    // Set while a drag runs; process-wide because the system runs one drag at a time.
    static DRAGGING: std::sync::LazyLock<Arc<AtomicBool>> = std::sync::LazyLock::new(Default::default);
    source::start(paths, effect::allowed_mask(allowed), &DRAGGING, &ended)
}
