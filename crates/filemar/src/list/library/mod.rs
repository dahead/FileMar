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

use super::FileList;
use super::built::{Built, ViewStamp};
use super::geom::Rect;
use crate::list::view_cx::{ViewMut, ViewRead};
use crate::shared::Shared;
use filemar_core::folder_colors::Rgb;
use filemar_core::settings::ViewMode;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::LocalPath;
use filemar_scenes::library::{Shelf, Volume};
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
    shown: Vec<ItemIx>,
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
    sorted: Option<filemar_fs::listing::SortOrder>,
    /// The first shelf's items and the subfolders, for the list's items and whether subfolders get shelves; and how
    /// many subfolders there are (for the boards' layout).
    shelved: Built<ShelvedKey, Shelved>,
    dir_count: usize,
    /// Where each board of the first shelf starts in its items, and the items, their sizes (content version) and the
    /// width it was made for.
    rows: Vec<u32>,
    rows_key: Option<(Option<ShelvedKey>, u64, u32)>,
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
    seen_cursor: Option<ItemIx>,
    /// Scroll the cursor's board into view in the next frame.
    reveal: bool,
    /// What a drag is over: a shelf (its plate) or a box.
    drop: Option<Spot>,
    press: Option<input::Press>,
}

/// What [`Shelved`] is taken from: the shown items, and whether subfolders get shelves.
type ShelvedKey = (ViewStamp, bool);

/// The first shelf's items (list items in shelf order) and their volumes, and the subfolders (one shelf each, list
/// items).
#[derive(Default)]
pub(super) struct Shelved {
    pub(crate) files: Vec<ItemIx>,
    pub(crate) volumes: Vec<Volume>,
    pub(crate) dirs: Vec<ItemIx>,
}

impl Library {
    /// Whether subfolders get shelves of their own (a folder on this computer, not search results).
    pub(super) fn local(&self, vcx: &ViewRead<'_>) -> bool {
        !vcx.in_search() && vcx.core.place().kind().items_local()
    }

    /// The tooltip to show: the hovered piece on screen and a key of what it shows. None once the list changed
    /// after the last paint: the piece's indices belong to the old items.
    pub(in crate::list) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        let current = self.shelved(vcx).is_some();
        let (rect, spot) = self.tip.filter(|_| vcx.core.mode() == ViewMode::Library && current)?;
        Some((rect, spot.key()))
    }

    /// The first shelf's items and the subfolders, while they were taken from the list as it is now; `None` between
    /// a change and the next paint.
    pub(super) fn shelved(&self, vcx: &ViewRead<'_>) -> Option<&Shelved> {
        self.shelved.get((vcx.core.view_stamp(), self.local(vcx)))
    }

    /// The list was refreshed: every shelf is read again once in view.
    pub(in crate::list) fn refreshed(&mut self) {
        self.refreshes += 1;
    }

    /// The watcher saw subfolders of the shown folder change: their shelves are read again once in view.
    pub(in crate::list) fn changes(&mut self, vcx: &mut ViewMut<'_>, updated: &[ItemIx]) {
        for &i in updated {
            if vcx.core.listing().contains(i) && vcx.core.listing()[i].is_dir() {
                let name = vcx.core.listing().os_name(i).to_owned();
                self.mark_stale(&name);
            }
        }
    }

    /// File operations changed `folders`: the shelves of those that are subfolders here are read again.
    pub(in crate::list) fn folders_changed(
        &mut self,
        vcx: &mut ViewMut<'_>,
        folders: &[PathBuf],
        cx: &mut gpui::Context<FileList>,
    ) {
        let Some(root) = self.root.clone() else { return };
        let case = filemar_platform::current().path_case();
        let mut any = false;
        for f in folders {
            let Some(parent) = f.parent() else { continue };
            if case.same_path(parent, &root)
                && let Some(name) = f.file_name()
            {
                any |= self.mark_stale(&name.to_owned());
            }
        }
        if any && vcx.core.mode() == ViewMode::Library {
            cx.notify();
        }
    }

    /// The shelf of subfolder `name` is read again once in view (it stays shown until then); returns whether it
    /// was known.
    fn mark_stale(&mut self, name: &OsString) -> bool {
        let lib = self;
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
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        if self.root.as_deref() != Some(vcx.core.folder()) {
            self.cancel_all();
            self.root = Some(vcx.core.folder().to_path_buf());
            self.shelves.clear();
            (self.scroll, self.cursor, self.anchor, self.hovered, self.tip, self.drop) =
                (0.0, None, None, None, None, None);
            self.seen_cursor = None;
            self.seen_refreshes = self.refreshes;
        } else if self.seen_refreshes != self.refreshes {
            self.seen_refreshes = self.refreshes;
            self.cancel_all();
            for state in self.shelves.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
            self.shelves.retain(|_, s| matches!(s, ShelfState::Read(_)));
        }
        if self.sorted != Some(vcx.core.shown().sort()) {
            self.sorted = Some(vcx.core.shown().sort());
            for state in self.shelves.values_mut() {
                if let ShelfState::Read(r) = state {
                    r.stale = true;
                }
            }
        }
        self.sync_items(vcx);
        self.sync_shelves(vcx, cx);
        self.follow_cursor(vcx);
    }

    /// Cancels every running reading; their results are dropped.
    fn cancel_all(&mut self) {
        self.generation += 1;
        self.running = 0;
        for state in self.shelves.values_mut() {
            match state {
                ShelfState::Reading { control, .. } => control.cancel(),
                ShelfState::Read(r) => r.again.take().iter().for_each(Control::cancel),
                ShelfState::Failed { .. } => {}
            }
        }
        self.shelves.retain(|_, s| !matches!(s, ShelfState::Reading { .. }));
    }

    /// The first shelf's items and the subfolders, again after the list changed.
    fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let local = self.local(&vcx.read());
        let Some(sh) = self.shelved.rebuild((vcx.core.view_stamp(), local)) else { return };
        sh.files.clear();
        sh.dirs.clear();
        sh.volumes.clear();
        for &i in vcx.core.shown().view() {
            let it = vcx.core.listing().item(i);
            if it.is_dir() && local {
                sh.dirs.push(i);
            } else {
                sh.files.push(i);
            }
        }
        // Stable: e-books first, the boxes last, each part in the list's order.
        let listing = vcx.core.listing();
        let volume = |i: ItemIx| Volume::of(listing.name(i), listing.item(i).is_dir());
        sh.files.sort_by_key(|&i| volume(i).rank());
        sh.volumes.extend(sh.files.iter().map(|&i| volume(i)));
        self.dir_count = sh.dirs.len();
    }

    /// Follows the hidden items setting and the folder colors on the read shelves.
    fn sync_shelves(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        let colors = &Shared::get(cx).settings().folder_colors;
        let (hidden, root) = (vcx.core.shown().show_hidden(), vcx.core.folder().to_path_buf());
        for (name, state) in &mut self.shelves {
            let ShelfState::Read(r) = state else { continue };
            if r.hidden != hidden {
                r.hidden = hidden;
                let listing = &r.shelf.listing;
                r.shown.clear();
                r.shown.extend(r.shelf.order.iter().copied().filter(|&i| hidden || !listing.item(i).is_hidden()));
                r.colors_version = u64::MAX;
            }
            if r.colors_version != colors.version() {
                r.colors_version = colors.version();
                let folder = root.join(name);
                let listing = &r.shelf.listing;
                r.colors.clear();
                r.colors.extend(r.shown.iter().map(|&i| {
                    listing.item(i).is_dir().then(|| colors.inherited(&folder.join(listing.os_name(i)))).flatten()
                }));
            }
        }
    }

    /// The shelf of subfolder shelf `s` (1..), read.
    fn shelf(&self, vcx: &ViewRead<'_>, s: u32) -> Option<&ReadShelf> {
        let &item = self.shelved(vcx)?.dirs.get((s as usize).checked_sub(1)?)?;
        self.shelves.get(vcx.core.listing().os_name(item))?.read()
    }

    /// The folder shelf `s` stands for (0: the shown folder).
    fn shelf_path(&self, vcx: &ViewRead<'_>, s: u32) -> Option<PathBuf> {
        if s == 0 {
            return Some(vcx.core.folder().to_path_buf());
        }
        let &item = self.shelved(vcx)?.dirs.get(s as usize - 1)?;
        Some(vcx.item_path(item))
    }

    /// The folder of shelf `s` on this computer (for the e-books' covers); `None` where the shown folder is not one.
    fn local_shelf<'v>(&self, vcx: &'v ViewRead<'_>, s: u32) -> Option<std::borrow::Cow<'v, LocalPath>> {
        if s == 0 {
            return vcx.core.place().local_folder().map(std::borrow::Cow::Borrowed);
        }
        let &item = self.shelved(vcx)?.dirs.get(s as usize - 1)?;
        vcx.local_item(item).map(|i| std::borrow::Cow::Owned(i.path()))
    }
}
