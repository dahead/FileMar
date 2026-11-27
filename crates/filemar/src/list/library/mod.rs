//! The library view (`ViewMode::Library`, core `library`): the folder as a bookcase that scrolls down. Its own
//! files are the books of the first shelf (as many boards as they need), each subfolder is a shelf of its own with
//! a brass plate naming it and at most one shelf width of books, then a "+N more" end piece; folders inside a
//! subfolder stand as closed boxes at its end. A book's spine is as thick as the logarithm of its size, its height
//! and look follow its kind, its color its file class. Subfolders are read by workers only once their shelf comes
//! into view ([`read`]); server folders, search results and virtual folders put every item on the first shelf.
//! Books of the first shelf and the plates are the list's own items; books and boxes of subfolder shelves are kept
//! as the selection below the folder (`list/deep.rs`), so every command works on all of them. [`layout`] places
//! the boards and volumes, [`paint`] paints a frame, [`input`] handles mouse and keyboard, [`pick`] maps volumes to
//! items, selection, tooltips and drops.

mod input;
mod layout;
mod list_view;
mod paint;
mod pick;
mod read;
pub(in crate::list) use list_view::LibraryView;

use super::FileList;
use super::geom::Rect;
use crate::shared::Shared;
use filemar_core::control::Control;
use filemar_core::folder_colors::Rgb;
use filemar_core::library::{Shelf, Volume};
use filemar_core::settings::ViewMode;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

pub(super) use read::LibraryMsg;

/// What lies under the pointer, or what the keyboard is on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Spot {
    /// A volume: its shelf (0: the folder's own items) and its place among the shelf's shown volumes.
    Book(u32, u32),
    /// The name plate of a shelf (0: the shown folder's own).
    Plate(u32),
    /// The end piece of a shelf that holds more than one shelf width.
    More(u32),
}

impl Spot {
    fn shelf(self) -> u32 {
        match self {
            Spot::Book(s, _) | Spot::Plate(s) | Spot::More(s) => s,
        }
    }

    /// A number for the spot (a tooltip's id, what a drag is over).
    fn key(self) -> u64 {
        match self {
            Spot::Book(s, k) => (u64::from(s) << 32) | u64::from(k),
            Spot::Plate(s) => (1 << 62) | u64::from(s),
            Spot::More(s) => (1 << 63) | u64::from(s),
        }
    }
}

/// A piece drawn in the last frame: where it is and what it is.
#[derive(Clone, Copy)]
struct Hit {
    rect: Rect,
    spot: Spot,
}

/// A subfolder's shelf.
enum ShelfState {
    Reading { control: Control, seen: u64 },
    Read(ReadShelf),
    Failed { error: String, seen: u64 },
}

/// A shelf that was read: its items, the shown ones in shelf order (hidden ones left out unless shown), the
/// folder colors of its boxes, and whether it is to be read again once in view.
struct ReadShelf {
    shelf: Arc<Shelf>,
    shown: Vec<u32>,
    hidden: bool,
    colors: Vec<Option<Rgb>>,
    colors_version: u64,
    stale: bool,
    seen: u64,
    /// The reading of it again while it stays shown (counted in `running` like [`ShelfState::Reading`]).
    again: Option<Control>,
}

impl ShelfState {
    fn seen(&self) -> u64 {
        match self {
            ShelfState::Reading { seen, .. } | ShelfState::Failed { seen, .. } => *seen,
            ShelfState::Read(r) => r.seen,
        }
    }

    fn read(&self) -> Option<&ReadShelf> {
        match self {
            ShelfState::Read(r) => Some(r),
            _ => None,
        }
    }

    /// Whether a worker reads it (counted in `running`).
    fn reading(&self) -> bool {
        match self {
            ShelfState::Reading { .. } => true,
            ShelfState::Read(r) => r.again.is_some(),
            ShelfState::Failed { .. } => false,
        }
    }
}

#[derive(Default)]
pub(super) struct Library {
    /// The shown folder, and the reading of its shelves (results of an older one are dropped).
    root: Option<PathBuf>,
    generation: u64,
    /// The subfolders' shelves by folder name, the readings running and a count of the frames (a shelf's `seen`).
    shelves: HashMap<OsString, ShelfState>,
    running: usize,
    frame: u64,
    refreshes: u64,
    seen_refreshes: u64,
    /// The sort order the shelves were read with (another one reads them again once in view).
    sorted: Option<filemar_core::listing::sort::SortOrder>,
    /// The first shelf's items (list items in shelf order) and their volumes, the subfolders (one shelf each, list
    /// items), and what they were made for.
    files: Vec<u32>,
    volumes: Vec<Volume>,
    dirs: Vec<u32>,
    items_key: Option<(u64, u64, u64, bool)>,
    /// Where each board of the first shelf starts in `files`, and the items and width it was made for.
    rows: Vec<u32>,
    rows_key: Option<((u64, u64, u64, bool), u32)>,
    /// The view's area and how far the bookcase is scrolled down.
    area: Rect,
    scroll: f32,
    /// What the last frame drew, and the boards in view (board, top edge).
    hits: Vec<Hit>,
    boards: Vec<(u32, f32)>,
    hovered: Option<Spot>,
    tip: Option<(Rect, Spot)>,
    /// The keyboard's volume, the volume a Shift click extends from (with its path: the shelves may change before
    /// the next click), and the list's cursor item it last followed.
    cursor: Option<Spot>,
    anchor: Option<(Spot, PathBuf)>,
    seen_cursor: Option<u32>,
    /// Scroll the cursor's board into view in the next frame.
    reveal: bool,
    /// What a drag is over: a shelf (its plate) or a box.
    drop: Option<Spot>,
    press: Option<input::Press>,
}

impl FileList {
    pub(super) fn is_library(&self) -> bool {
        self.core.mode() == ViewMode::Library
    }

    /// Whether subfolders get shelves of their own (a folder on this computer, not search results).
    fn library_local(&self) -> bool {
        self.search.is_none() && self.has_local_items()
    }

    /// The tooltip to show: the hovered piece on screen and a key of what it shows. None once the list changed
    /// after the last paint: the piece's indices belong to the old items.
    pub(in crate::list) fn library_tip(&self) -> Option<(Rect, u64)> {
        let current = self.views.library.items_key == Some(self.library_items_key());
        let (rect, spot) = self.views.library.tip.filter(|_| self.is_library() && current)?;
        Some((rect, spot.key()))
    }

    /// What the first shelf's items and the subfolders were taken from (see [`Self::library_sync_items`]).
    fn library_items_key(&self) -> (u64, u64, u64, bool) {
        (self.core.load_generation, self.core.content_version, self.core.view_version, self.library_local())
    }

    /// The list was refreshed: every shelf is read again once in view.
    pub(in crate::list) fn library_refreshed(&mut self) {
        // A state not made yet has no scan to tell apart from a refreshed one.
        if let Some(state) = self.views.library.made_mut() {
            state.refreshes += 1;
        }
    }

    /// The watcher saw subfolders of the shown folder change: their shelves are read again once in view.
    pub(in crate::list) fn library_changes(&mut self, updated: &[u32]) {
        for &i in updated {
            let i = i as usize;
            if i < self.core.listing.len() && self.core.listing.item(i).is_dir() {
                let name = self.core.listing.os_name(i).to_owned();
                self.library_mark_stale(&name);
            }
        }
    }

    /// File operations changed `folders`: the shelves of those that are subfolders here are read again.
    pub fn library_folders_changed(&mut self, folders: &[PathBuf], cx: &mut gpui::Context<Self>) {
        let Some(root) = self.views.library.root.clone() else { return };
        let case = self.core.platform.path_case();
        let mut any = false;
        for f in folders {
            let Some(parent) = f.parent() else { continue };
            if case.eq(&parent.to_string_lossy(), &root.to_string_lossy())
                && let Some(name) = f.file_name()
            {
                any |= self.library_mark_stale(&name.to_owned());
            }
        }
        if any && self.is_library() {
            cx.notify();
        }
    }

    /// The shelf of subfolder `name` is read again once in view (it stays shown until then); returns whether it
    /// was known.
    fn library_mark_stale(&mut self, name: &OsString) -> bool {
        let Some(lib) = self.views.library.made_mut() else { return false };
        match lib.shelves.get_mut(name) {
            Some(ShelfState::Read(r)) => {
                // A reading on its way may have missed the change: read once more.
                if let Some(again) = r.again.take() {
                    again.cancel();
                    lib.running = lib.running.saturating_sub(1);
                }
                r.stale = true;
                true
            }
            Some(ShelfState::Reading { control, .. }) => {
                control.cancel();
                lib.shelves.remove(name);
                lib.running = lib.running.saturating_sub(1);
                true
            }
            Some(ShelfState::Failed { .. }) => {
                lib.shelves.remove(name);
                true
            }
            None => false,
        }
    }

    /// Keeps the bookcase fitting the tab's folder (each paint): another folder starts over, a refresh reads every
    /// shelf again once in view; the first shelf's items and the subfolders follow the list.
    fn library_sync(&mut self, cx: &gpui::App) {
        if self.views.library.root.as_deref() != Some(self.core.folder.as_path()) {
            self.library_cancel_all();
            let lib = &mut *self.views.library;
            lib.root = Some(self.core.folder.clone());
            lib.shelves.clear();
            (lib.scroll, lib.cursor, lib.anchor, lib.hovered, lib.tip, lib.drop) = (0.0, None, None, None, None, None);
            lib.seen_cursor = None;
            lib.seen_refreshes = lib.refreshes;
        } else if self.views.library.seen_refreshes != self.views.library.refreshes {
            self.views.library.seen_refreshes = self.views.library.refreshes;
            self.library_cancel_all();
            for state in self.views.library.shelves.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
            self.views.library.shelves.retain(|_, s| matches!(s, ShelfState::Read(_)));
        }
        if self.views.library.sorted != Some(self.core.sort) {
            self.views.library.sorted = Some(self.core.sort);
            for state in self.views.library.shelves.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
        }
        self.library_sync_items();
        self.library_sync_shelves(cx);
        self.library_follow_cursor();
    }

    /// Cancels every running reading; their results are dropped.
    fn library_cancel_all(&mut self) {
        let lib = &mut *self.views.library;
        lib.generation += 1;
        lib.running = 0;
        for state in lib.shelves.values_mut() {
            match state {
                ShelfState::Reading { control, .. } => control.cancel(),
                ShelfState::Read(r) => r.again.take().iter().for_each(Control::cancel),
                ShelfState::Failed { .. } => {}
            }
        }
        lib.shelves.retain(|_, s| !matches!(s, ShelfState::Reading { .. }));
    }

    /// The first shelf's items and the subfolders, again after the list changed.
    fn library_sync_items(&mut self) {
        let key = self.library_items_key();
        let local = key.3;
        if self.views.library.items_key == Some(key) {
            return;
        }
        let lib = &mut *self.views.library;
        lib.items_key = Some(key);
        lib.files.clear();
        lib.dirs.clear();
        lib.volumes.clear();
        for &i in &self.core.view {
            let it = self.core.listing.item(i as usize);
            if it.is_dir() && local {
                lib.dirs.push(i);
            } else {
                lib.files.push(i);
            }
        }
        // Stable: e-books first, the boxes last, each part in the list's order.
        let listing = &self.core.listing;
        let volume = |i: u32| Volume::of(listing.name(i as usize), listing.item(i as usize).is_dir());
        lib.files.sort_by_key(|&i| volume(i).rank());
        lib.volumes.extend(lib.files.iter().map(|&i| volume(i)));
    }

    /// Follows the hidden items setting and the folder colors on the read shelves.
    fn library_sync_shelves(&mut self, cx: &gpui::App) {
        let colors = &Shared::get(cx).settings.folder_colors;
        let (hidden, root) = (self.core.show_hidden, self.core.folder.clone());
        for (name, state) in &mut self.views.library.shelves {
            let ShelfState::Read(r) = state else { continue };
            if r.hidden != hidden {
                r.hidden = hidden;
                let listing = &r.shelf.listing;
                r.shown.clear();
                r.shown
                    .extend(r.shelf.order.iter().copied().filter(|&i| hidden || !listing.item(i as usize).is_hidden()));
                r.colors_version = u64::MAX;
            }
            if r.colors_version != colors.version() {
                r.colors_version = colors.version();
                let folder = root.join(name);
                let listing = &r.shelf.listing;
                r.colors.clear();
                r.colors.extend(r.shown.iter().map(|&i| {
                    let i = i as usize;
                    listing.item(i).is_dir().then(|| colors.inherited(&folder.join(listing.os_name(i)))).flatten()
                }));
            }
        }
    }

    /// The shelf of subfolder shelf `s` (1..), read.
    fn library_shelf(&self, s: u32) -> Option<&ReadShelf> {
        let &item = self.views.library.dirs.get((s as usize).checked_sub(1)?)?;
        self.views.library.shelves.get(self.core.listing.os_name(item as usize))?.read()
    }

    /// The folder shelf `s` stands for (0: the shown folder).
    fn library_shelf_path(&self, s: u32) -> Option<PathBuf> {
        if s == 0 {
            return Some(self.core.folder.clone());
        }
        let &item = self.views.library.dirs.get(s as usize - 1)?;
        Some(self.item_path(item as usize))
    }
}
