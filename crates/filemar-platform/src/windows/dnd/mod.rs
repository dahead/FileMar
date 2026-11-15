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

#[cfg(test)]
mod tests {
    use super::super::pidl::FolderItems;
    use super::super::util::Ole;
    use super::data;
    use windows::Win32::Foundation::HWND;

    /// A selection from several folders (search results) was addressed relative to the first item's folder: the
    /// drag carried that folder's items of the same names, or nothing.
    #[test]
    fn a_drag_of_items_from_several_folders_carries_each_item() {
        let _ole = Ole::init().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a"), dir.path().join("b"));
        for (folder, name) in [(&a, "same.txt"), (&b, "same.txt"), (&b, "only-b.txt")] {
            std::fs::create_dir_all(folder).unwrap();
            std::fs::write(folder.join(name), name).unwrap();
        }
        let paths = vec![a.join("same.txt"), b.join("only-b.txt"), b.join("same.txt")];
        let items = FolderItems::new(&paths).unwrap();
        let carried = data::paths(&items.data_object(HWND::default()).unwrap()).unwrap();
        let canonical = |p: &std::path::PathBuf| std::fs::canonicalize(p).unwrap();
        assert_eq!(carried.iter().map(canonical).collect::<Vec<_>>(), paths.iter().map(canonical).collect::<Vec<_>>());
    }
}
