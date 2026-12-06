//! The library view (`MODE`, its UI-free [`model`]): the folder as a bookcase that scrolls down. Its own files are the
//! books of the first shelf (as many boards as they need), each subfolder is a shelf of its own with a brass plate
//! naming it and at most one shelf width of books, then a "+N more" end piece; folders inside a subfolder stand as
//! closed boxes at its end. A book's spine is as thick as the logarithm of its size, its height and look follow its
//! kind, its color its file class. Subfolders are read by workers only once their shelf comes into view ([`read`]);
//! server folders, search results and virtual folders put every item on the first shelf. Books of the first shelf and
//! the plates are the list's own items; books and boxes of subfolder shelves are kept as the selection below the folder
//! (`filemar_view::deep`), so every command works on all of them. [`layout`] places the boards and volumes, [`paint`]
//! paints a frame, [`input`] handles mouse and keyboard, [`pick`] maps volumes to items, selection, tooltips and drops.

mod input;
mod layout;
mod list_view;
mod model;
mod paint;
mod pick;
mod read;
mod shelves;
mod theme;

use crate::model::Volume;
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::LocalPath;
use filemar_ui_base::geom::Rect;
use filemar_view::built::{Built, ViewStamp};
use filemar_view::registry::{ModeSpec, ViewSpec, empty_of, make_of};
use filemar_view::scan_job::Feed;
use filemar_view::view_cx::{ViewMut, ViewRead};
use filemar_view::view_parts::{DropState, HitMap, Hover, Picks};
use std::path::PathBuf;

pub(crate) use shelves::{LibraryMsg, ShelfError};
use shelves::{ReadShelf, ShelfState, Shelves};

/// The view's id, the address of its worker messages.
pub(crate) const ID: ViewId = ViewId::new("library");

/// The view's mode.
pub(crate) const MODE: ModeId = ModeId::new("Library");

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.library"),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
        part: filemar_view::view_submenu::SubmenuPart::First,
    }],
    commands: &[],
    make: make_of::<Library>,
    empty: empty_of::<Library>,
    folder_look: false,
    stays_on_browse: false,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Makes,
    settings: None,
};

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

#[derive(Default)]
pub(crate) struct Library {
    /// The subfolders' shelves and their reading.
    shelves: Shelves,
    /// The first shelf's items and the subfolders, for the list's items and whether subfolders get shelves; and how
    /// many subfolders there are (for the boards' layout).
    shelved: Built<ShelvedKey, Shelved>,
    dir_count: usize,
    /// Where each board of the first shelf starts in its items, and the items, their sizes (content version) and the
    /// width it was made for.
    rows: Vec<u32>,
    rows_key: Option<(Option<ShelvedKey>, u64, u32)>,
    /// The view's area, how far the bookcase is scrolled down and what the last frame drew; the boards in view
    /// (board, top edge).
    map: HitMap<Hit>,
    boards: Vec<(u32, f32)>,
    hover: Hover<Spot>,
    /// The keyboard's volume, the volume a Shift click extends from (with its path: the shelves may change before
    /// the next click), and the list's cursor item it last followed.
    picks: Picks<Spot, (Spot, PathBuf)>,
    /// Scroll the cursor's board into view in the next frame.
    reveal: bool,
    /// What a drag is over (a shelf by its plate, or a box), and the press waiting for its release.
    drops: DropState<Spot, input::Press>,
}

/// What [`Shelved`] is taken from: the shown items, and whether subfolders get shelves.
type ShelvedKey = (ViewStamp, bool);

/// The first shelf's items (list items in shelf order) and their volumes, and the subfolders (one shelf each, list
/// items).
#[derive(Default)]
pub(crate) struct Shelved {
    pub(crate) files: Vec<ItemIx>,
    pub(crate) volumes: Vec<Volume>,
    pub(crate) dirs: Vec<ItemIx>,
}

impl Library {
    /// Whether subfolders get shelves of their own (a folder on this computer, not search results).
    pub(crate) fn local(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.feed() == Feed::Disk
    }

    /// The tooltip to show: the hovered piece on screen and a key of what it shows. None once the list changed
    /// after the last paint: the piece's indices belong to the old items.
    pub(crate) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<(Rect, u64)> {
        let current = self.shelved(vcx).is_some();
        let (rect, spot) = self.hover.tip().filter(|_| vcx.core.mode() == crate::MODE && current)?;
        Some((rect, spot.key()))
    }

    /// The first shelf's items and the subfolders, while they were taken from the list as it is now; `None` between
    /// a change and the next paint.
    pub(crate) fn shelved(&self, vcx: &ViewRead<'_>) -> Option<&Shelved> {
        self.shelved.get((vcx.core.view_stamp(), self.local(vcx)))
    }

    /// The watcher saw subfolders of the shown folder change: their shelves are read again once in view.
    pub(crate) fn changes(&mut self, vcx: &mut ViewMut<'_>, updated: &[ItemIx]) {
        for &i in updated {
            if vcx.core.listing().contains(i) && vcx.core.listing()[i].is_dir() {
                let name = vcx.core.listing().os_name(i).to_owned();
                self.shelves.mark_stale(&name);
            }
        }
    }

    /// File operations changed `folders`: the shelves of those that are subfolders here are read again.
    pub(crate) fn folders_changed(&mut self, vcx: &mut ViewMut<'_>, folders: &[LocalPath]) {
        let Some(root) = self.shelves.root().map(PathBuf::from) else { return };
        let case = filemar_platform::current().path_case();
        let mut any = false;
        for f in folders {
            let Some(parent) = f.parent() else { continue };
            if case.same_path(parent, &root)
                && let Some(name) = f.file_name()
            {
                any |= self.shelves.mark_stale(&name.to_owned());
            }
        }
        if any && vcx.core.mode() == crate::MODE {
            vcx.notify();
        }
    }

    /// Keeps the bookcase fitting the tab's folder (each paint): another folder starts over, a refresh reads every
    /// shelf again once in view; the first shelf's items and the subfolders follow the list.
    fn sync(&mut self, vcx: &mut ViewMut<'_>, cx: &gpui::App) {
        if self.shelves.follow(vcx.core.folder(), vcx.core.shown().sort(), vcx.core.content().refresh_generation()) {
            self.map.set_scroll(0.0);
            self.picks.clear();
            self.hover.clear();
            self.drops.set_drop(None);
        }
        self.sync_items(vcx);
        let colors = &vcx.host().settings(cx).list.folder_colors;
        self.shelves.follow_settings(vcx.core.shown().show_hidden(), vcx.core.folder(), colors);
        self.follow_cursor(vcx);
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
        let volume = |i: ItemIx| Volume::of(&listing.file_type(i));
        sh.files.sort_by_key(|&i| volume(i).rank());
        sh.volumes.extend(sh.files.iter().map(|&i| volume(i)));
        self.dir_count = sh.dirs.len();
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
        Some(vcx.item_location(item)?.to_path_buf())
    }

    /// The folder of shelf `s` on this computer (for the e-books' covers); `None` where the shown folder is not one.
    fn local_shelf<'v>(&self, vcx: &'v ViewRead<'_>, s: u32) -> Option<std::borrow::Cow<'v, LocalPath>> {
        if s == 0 {
            return vcx.core.local_folder().map(std::borrow::Cow::Borrowed);
        }
        let &item = self.shelved(vcx)?.dirs.get(s as usize - 1)?;
        vcx.local_item(item).map(|i| std::borrow::Cow::Owned(i.path()))
    }
}
