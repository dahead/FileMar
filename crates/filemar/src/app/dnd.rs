//! Dragging files out of the window. GPUI hands a drag that leaves the window to the system itself where its
//! backend can (Wayland, through `external_drag_payload` on the list rows, see [`external_payload`]); elsewhere
//! (Windows) the window watches the drag and passes it to `Platform::start_file_drag` when the pointer leaves.
//! X11 cannot drag files out yet. Drops into filemar are GPUI's (`crate::drop`).

use super::Root;
use crate::drop::FileDrag;
use crate::shared::Shared;
use filemar_platform::dnd::{DropEffect, DropEffects};
use gpui::{App, Bounds, Context, DragMoveEvent, ExternalDragPayload, FileDragPaths, Point, Window};
use std::sync::{Arc, Mutex};

impl Root {
    /// A file drag started in this window moved (wherever the pointer is): outside the window it goes to the
    /// system where GPUI does not do that itself.
    pub fn file_drag_moved(&mut self, e: &DragMoveEvent<FileDrag>, window: &mut Window, cx: &mut Context<Self>) {
        let inside = Bounds::new(Point::default(), window.viewport_size()).contains(&e.event.position);
        let Some(drag) = e.drag(cx).current() else { return };
        // The shelf's drop zone shows for files it could take (not its own, nor items inside a ZIP file).
        self.shelf_drag_moved(!drag.from_shelf && drag.prepared.is_none() && !drag.paths.is_empty(), cx);
        let key = Arc::as_ptr(&drag) as usize;
        if inside || self.fops.drag_out_tried == key {
            return;
        }
        // Items on a server stay inside filemar: other programs could not read their paths.
        if drag.paths.iter().any(|p| filemar_core::remote::is_remote(p)) {
            self.fops.drag_out_tried = key;
            return;
        }
        // ZIP items leave as their extracted copies, once these are ready (copy only).
        let (paths, allowed) = match drag.prepared.as_ref().map(|p| p.get()) {
            None => (drag.paths.to_vec(), DropEffects::COPY_MOVE),
            Some(Some(Ok(paths))) => {
                if let Some(p) = &drag.prepared {
                    p.keep();
                }
                (paths.clone(), DropEffects { copy: true, move_: false, link: false })
            }
            Some(Some(Err(_))) => {
                self.fops.drag_out_tried = key;
                return;
            }
            // Not extracted yet: the next pointer move tries again.
            Some(None) => return,
        };
        self.fops.drag_out_tried = key;
        let (tx, rx) = futures::channel::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let ended = Arc::new(move |effect: DropEffect| {
            if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = tx.send(effect);
            }
        });
        match Shared::get(cx).platform.start_file_drag(&paths, allowed, ended) {
            Ok(()) => {
                cx.stop_active_drag(window);
                // A target that moved the files: the lists showing their folder read it again.
                let folders: Vec<_> = paths.iter().filter_map(|p| p.parent().map(|f| f.to_path_buf())).collect();
                // Items dragged out of the shelf leave it once another program took them.
                let shelf_items = drag.from_shelf.then(|| drag.paths.to_vec());
                cx.spawn(async move |root, cx| {
                    let effect = rx.await;
                    if let (Some(items), Ok(DropEffect::Copy | DropEffect::Move)) = (&shelf_items, &effect) {
                        let _ = root.update(cx, |_, cx| crate::shelf::remove(items, cx));
                    }
                    if effect == Ok(DropEffect::Move) {
                        let _ = root.update(cx, |root, cx| root.refresh_folders(&folders, cx));
                    }
                })
                .detach();
            }
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {}
            Err(e) => self.show_message(filemar_core::tf!("common.files_cannot_dragged_other", e), true, cx),
        }
    }
}

/// For `.external_drag_payload::<FileDrag>(crate::app::external_payload)` on list rows: what GPUI hands to the
/// system when the drag leaves the window (Wayland). ZIP items go as their extracted copies once ready.
pub fn external_payload(drag: &FileDrag, _: &mut Window, _: &mut App) -> Option<ExternalDragPayload> {
    let drag = drag.current()?;
    let entries: Vec<(std::path::PathBuf, bool)> = match drag.prepared.as_ref().map(|p| p.get()) {
        None => drag.paths.iter().cloned().zip(drag.dirs.iter().copied().chain(std::iter::repeat(false))).collect(),
        Some(Some(Ok(paths))) => {
            if let Some(p) = &drag.prepared {
                p.keep();
            }
            paths.iter().map(|p| (p.clone(), p.is_dir())).collect()
        }
        Some(_) => return None,
    };
    Some(ExternalDragPayload::Files(FileDragPaths::new(entries)))
}
