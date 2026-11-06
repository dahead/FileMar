//! Drag & drop in the file list: starting a drag of the selection, the list as a drop target (a folder item under
//! the pointer, otherwise the shown folder) with scrolling at the edges, and cut items shown faded.

use super::FileList;
use super::show::Frame;
use crate::drop::{self, FileDrag};
use crate::theme::metrics as m;
use egui::{Pos2, Ui, Vec2};
use filemar_core::listing::FileItem;
use filemar_platform::dnd::DropEffect;
use std::collections::HashSet;
use std::path::PathBuf;

/// Items cut to the clipboard (shown faded until they are pasted or something else is cut or copied).
#[derive(Default)]
pub struct CutMark {
    pub folder: PathBuf,
    pub names: HashSet<String>,
    /// Bumped with every change, so lists know when to look again.
    pub version: u64,
}

/// The cut items of the shown folder, by item index.
#[derive(Default)]
pub(super) struct CutItems {
    /// (cut version, load generation, item count) the set was built for.
    key: (u64, u64, usize),
    pub(super) items: HashSet<u32>,
}

/// Distance from the list edge (points) in which a drag scrolls the list.
const DRAG_SCROLL_EDGE: f32 = 28.0;

impl FileList {
    /// Follows the cut items of the clipboard (only work when the cut set, the folder or the items changed).
    pub(super) fn sync_cut(&mut self, cut: Option<&CutMark>) {
        let version = cut.map_or(0, |c| c.version);
        let key = (version, self.load_generation, self.listing.len());
        if self.cut.key == key {
            return;
        }
        self.cut.key = key;
        self.cut.items.clear();
        let Some(cut) = cut else { return };
        let case = self.platform.path_case();
        if cut.names.is_empty() {
            return;
        }
        if self.search.is_some() {
            self.cut_in_results(cut);
            return;
        }
        if case.path_key(&cut.folder) != case.path_key(&self.folder) {
            return;
        }
        for i in 0..self.listing.len() {
            if cut.names.contains(self.listing.name(i)) {
                self.cut.items.insert(i as u32);
            }
        }
    }

    /// Opacity of an item: hidden and cut items are faded.
    pub(super) fn fade(&self, item: u32, it: &FileItem) -> f32 {
        let same = self.compare_mark(item) == Some(filemar_core::compare::CompareMark::Same);
        if same || it.is_hidden() || (!self.cut.items.is_empty() && self.cut.items.contains(&item)) {
            m::HIDDEN_OPACITY
        } else {
            1.0
        }
    }

    /// The selection becomes a file drag (the pointer moved far enough after pressing on a selected item).
    /// Items inside a ZIP file are extracted on a worker right away, so they are ready (usually long before) the
    /// drop or the drag leaves the window.
    pub(super) fn start_drag(&mut self, ctx: &egui::Context) {
        let paths = self.selected_paths();
        if paths.is_empty() {
            return;
        }
        let prepared = self.is_read_only().then(|| {
            let prepared: crate::drop::Prepared = Default::default();
            let (cell, ctx, items) = (prepared.clone(), ctx.clone(), paths.clone());
            let spawned = std::thread::Builder::new().name("zip-drag".into()).spawn(move || {
                let _ = cell.set(crate::archive::materialize(&items).map_err(|e| e.to_string()));
                ctx.request_repaint();
            });
            if let Err(e) = spawned {
                let _ = prepared.set(Err(e.to_string()));
            }
            prepared
        });
        egui::DragAndDrop::set_payload(ctx, FileDrag { paths: paths.into(), prepared });
    }
}

/// The list as a drop target in this frame: a folder item under the pointer takes the files, otherwise the shown
/// folder. Dragged folders themselves refuse.
pub(super) fn drop_target(list: &mut FileList, ui: &Ui, frame: &Frame) {
    list.drop_row = None;
    let ctx = ui.ctx();
    let Some(drag) = drop::current(ctx) else { return };
    if list.is_read_only() {
        if frame.clip.contains(drag.pos) {
            drop::refuse(ctx);
        }
        return;
    }
    if !frame.clip.contains(drag.pos) {
        return;
    }
    scroll_at_edges(ui, frame, drag.pos);
    let content = drag.pos - frame.origin.to_vec2();
    if let Some(row) = frame.layout.hit(content, list.view.len()) {
        let item = list.view[row] as usize;
        if list.listing.item(item).is_dir() {
            let path = list.item_path(item);
            if drag.paths.contains(&path) {
                drop::refuse(ctx);
                return;
            }
            if drop::offer_here(ctx, &path).is_some_and(|e| e != DropEffect::None) {
                list.drop_row = Some(row);
            }
            return;
        }
    }
    drop::offer_here(ctx, &list.folder);
}

fn scroll_at_edges(ui: &Ui, frame: &Frame, p: Pos2) {
    let dt = ui.input(|i| i.stable_dt).min(0.05);
    let speed = |depth: f32| (1.0 - depth / DRAG_SCROLL_EDGE).clamp(0.2, 1.0) * m::AUTOSCROLL_SPEED * dt;
    let mut scroll = Vec2::ZERO;
    if p.y < frame.clip.top() + DRAG_SCROLL_EDGE {
        scroll.y = speed(p.y - frame.clip.top());
    } else if p.y > frame.clip.bottom() - DRAG_SCROLL_EDGE {
        scroll.y = -speed(frame.clip.bottom() - p.y);
    }
    if scroll != Vec2::ZERO {
        ui.scroll_with_delta(scroll);
        ui.ctx().request_repaint();
    }
}
