//! Dragging files out of the window. GPUI hands a drag that leaves the window to the system itself where its
//! backend can (Wayland, through `external_drag_payload` on the list rows: `crate::drop::external_payload`);
//! elsewhere (Windows) the window watches the drag and passes it to `WindowChrome::start_file_drag` when the pointer
//! leaves. X11 cannot drag files out yet. Drops into filemar are GPUI's (`crate::drop`); what a drop does in the
//! window it lands in is [`WindowDrops`].

use super::Root;
use super::file_ops;
use super::file_ops::Transfers;
use super::item_actions;
use super::part::WinCx;
use crate::action_error::Action;
use crate::drop::{Drag, DropHost, FileDrag};
use filemar_core::tags::TagChange;
use filemar_fs::path::{ItemPath, LocalPath};
use filemar_fs::tags::TagId;
use filemar_fs::transfer::{OpKind, TransferMode};
use filemar_platform::dnd::{DropEffect, DropEffects};
use filemar_ui_base::notice::Notice;
use gpui::{App, Bounds, Context, DragMoveEvent, ExternalPaths, Pixels, Point, SharedString, Window};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

/// What a drop does in the window it lands in (`crate::drop` calls it; installed at the start).
pub(crate) struct WindowDrops;

impl DropHost for WindowDrops {
    fn ui_font(&self, window: &Window, cx: &App) -> Option<SharedString> {
        window.root::<Root>().flatten().and_then(|r| r.read(cx).bars.frame().font())
    }

    fn carries_tabs(&self, paths: &ExternalPaths) -> bool {
        super::tab_drag_out::carries_tabs(paths)
    }

    fn drop_tabs(&self, paths: &ExternalPaths, window: &mut Window, cx: &mut App) -> bool {
        super::tab_drag_out::drop_carried_tabs(paths, window, cx)
    }

    fn tag(&self, paths: Vec<PathBuf>, tag: &TagId, window: &mut Window, cx: &mut App) {
        if let Some(root) = window.root::<Root>().flatten() {
            root.update(cx, |root, cx| {
                root.with_part(item_actions::at, window, cx, |_, wcx| {
                    super::tagging::tag_paths(paths, TagChange::Add(tag.clone()), wcx)
                })
            });
        }
    }

    fn link(&self, drag: &Drag, folder: LocalPath, window: &mut Window, cx: &mut App) {
        let Some(root) = window.root::<Root>().flatten() else { return };
        let paths = drag.paths().to_vec();
        let origin = root.read(cx).id;
        super::clipboard::make_links(paths, folder.into_path_buf(), &origin, cx);
    }

    fn transfer(&self, mode: TransferMode, drag: &Drag, folder: ItemPath, window: &mut Window, cx: &mut App) {
        let Some(root) = window.root::<Root>().flatten() else { return };
        let origin = root.read(cx).id;
        let folder = folder.into_path_buf();
        let Some(prepared) = drag.prepared().cloned() else {
            crate::ops::start(mode.into(), drag.paths().to_vec(), Some(folder), &origin, cx);
            return;
        };
        prepared.keep();
        root.update(cx, move |_, cx| {
            filemar_ui_base::worker::run(
                cx,
                "zip-drop",
                move || prepared.take(),
                move |root, result, cx| match result {
                    None => {}
                    Some(Ok(paths)) => {
                        let paths = paths.into_iter().map(LocalPath::into_path_buf).collect();
                        crate::ops::start(OpKind::Copy, paths, Some(folder), &origin, cx);
                    }
                    Some(Err(e)) => root.show_message(Notice::failure(Action::Extract.failed(e)), cx),
                },
            );
        });
    }
}

impl Transfers {
    /// A file drag started in this window moved to `at` (wherever the pointer is): outside the window it goes to the
    /// system where GPUI does not do that itself.
    pub(super) fn drag_moved(&mut self, drag: Arc<Drag>, at: Point<Pixels>, wcx: &mut WinCx<'_, '_>) {
        let (window, cx) = (&mut *wcx.window, &mut *wcx.cx);
        let inside = Bounds::new(Point::default(), window.viewport_size()).contains(&at);
        let key = Arc::as_ptr(&drag) as usize;
        if inside || self.drag_out_tried(key) {
            return;
        }
        // Items on a server stay inside filemar: other programs could not read their paths.
        if drag.sources().iter().any(|source| !source.is_local()) {
            self.set_drag_out_tried(key);
            return;
        }
        // ZIP items leave as their extracted copies, once these are ready (copy only).
        let (paths, allowed) = match drag.prepared().map(|p| p.get()) {
            None => (drag.paths().to_vec(), DropEffects::COPY_MOVE),
            Some(Some(Ok(paths))) => {
                if let Some(p) = drag.prepared() {
                    p.keep();
                }
                let paths = paths.iter().map(|p| p.to_path_buf()).collect();
                (paths, DropEffects { copy: true, move_: false, link: false })
            }
            Some(Some(Err(_))) => {
                self.set_drag_out_tried(key);
                return;
            }
            // Not extracted yet: the next pointer move tries again.
            Some(None) => return,
        };
        self.set_drag_out_tried(key);
        let (tx, rx) = futures::channel::oneshot::channel();
        let tx = Mutex::new(Some(tx));
        let ended = Arc::new(move |effect: DropEffect| {
            if let Some(tx) = tx.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = tx.send(effect);
            }
        });
        match filemar_platform::ui_thread().start_file_drag(&paths, allowed, ended) {
            Ok(()) => {
                cx.stop_active_drag(window);
                // A target that moved the files: the lists showing their folder read it again.
                let folders: Vec<_> = paths.iter().filter_map(|p| p.parent().map(|f| f.to_path_buf())).collect();
                // Items dragged out of the shelf leave it once another program took them.
                let shelf_items = drag.is_from_shelf().then(|| drag.sources().to_vec());
                cx.spawn_in(window, async move |root, cx| {
                    let effect = rx.await;
                    if let (Some(items), Ok(DropEffect::Copy | DropEffect::Move)) = (&shelf_items, &effect) {
                        let _ = root.update(cx, |_, cx| crate::shelf::remove(items, cx));
                    }
                    if effect == Ok(DropEffect::Move) {
                        let _ = root.update_in(cx, |root, window, cx| {
                            root.with_part(file_ops::at, window, cx, |t, wcx| t.refresh_folders(&folders, wcx))
                        });
                    }
                })
                .detach();
            }
            Err(e) if e.kind() == std::io::ErrorKind::Unsupported => {}
            Err(e) => self.show_message(Notice::failure(Action::DragOut.failed(e)), cx),
        }
    }
}

/// A file drag started in this window moved: the shelf shows its drop zone for files it could take (not its own, nor
/// items inside a ZIP file), the transfers hand the drag to the system outside the window. The window routes it
/// (its root element's drag handler).
pub(super) fn file_drag_moved(
    root: &mut Root,
    e: &DragMoveEvent<FileDrag>,
    window: &mut Window,
    cx: &mut Context<Root>,
) {
    let Some(drag) = e.drag(cx).current() else { return };
    let takes = !drag.is_from_shelf() && drag.prepared().is_none() && !drag.paths().is_empty();
    root.with_part(super::shelf::at, window, cx, |s, wcx| s.drag_moved(super::shelf::DragOver::of(takes), wcx.cx));
    let at = e.event.position;
    root.with_part(file_ops::at, window, cx, |t, wcx| t.drag_moved(drag, at, wcx));
}
