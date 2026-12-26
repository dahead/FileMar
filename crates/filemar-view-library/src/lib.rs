//! The library view (`MODE`, its UI-free [`model`]): the folder as a bookcase that scrolls down. Its own files are the
//! books of the first shelf (as many boards as they need), each subfolder is a shelf of its own with a brass plate
//! naming it and at most one shelf width of books, then a "+N more" end piece; folders inside a subfolder stand as
//! closed boxes at its end. A book's spine is as thick as the logarithm of its size, its height and look follow its
//! kind, its color its file class. Subfolders are read by workers only once their shelf comes into view ([`read`]);
//! server folders, search results and virtual folders put every item on the first shelf. Books of the first shelf and
//! the plates are the list's own items; books and boxes of subfolder shelves are kept as the selection below the folder
//! (`filemar_view::deep`), so every command works on all of them. [`layout`] places the boards and volumes, [`paint`]
//! paints a frame, [`input`] handles mouse and keyboard, [`pick`] maps volumes to items, selection, tooltips and drops;
//! [`spot`] names the pieces.

mod input;
mod layout;
mod list_view;
mod model;
mod paint;
mod pick;
mod read;
mod shelves;
mod spot;
mod theme;

use crate::layout::BoardInView;
use crate::model::{Shelf, SubShelf, Volume};
use crate::spot::{Hit, Shown, Spot, TipAt};
use filemar_core::settings::ModeId;
use filemar_core::settings::ViewId;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::{ItemPath, LocalPath};
use filemar_ui_base::pen::Pen;
use filemar_view::built::{Built, ViewStamp};
use filemar_view::registry::{FolderChange, ModeIcon, ModeSpec, ViewSpec, empty_of, make_of};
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

/// Books on a shelf, the last one leaning.
fn icon(p: &mut Pen<'_>) {
    p.rect(-5.25, 0.0, 3.5, 12.0);
    p.rect(-1.25, 1.0, 3.5, 10.0);
    p.outline(&[(1.8, -4.0), (4.3, -5.0), (7.3, 5.0), (4.8, 6.0)]);
    p.line((-7.5, 6.5), (7.5, 6.5));
}

/// The view's registration.
pub const SPEC: ViewSpec = ViewSpec {
    id: ID,
    modes: &[ModeSpec {
        mode: MODE,
        label: filemar_i18n::tr_mark!("cmd.library"),
        icon: ModeIcon(icon),
        submenu: Some(filemar_view::view_submenu::ViewSubmenu::ExploreViews),
        part: filemar_view::view_submenu::SubmenuPart::First,
    }],
    commands: &[],
    make: make_of::<Library>,
    empty: empty_of::<Library>,
    folder_look: false,
    stays_on_browse: false,
    folder_change: FolderChange::TurnsPage,
    marks_type_ahead: false,
    filter_marks: &[],
    deep: filemar_view::registry::DeepUse::Makes,
    groups: filemar_view::registry::GroupUse::Passes,
    settings: None,
    forget_widths: None,
};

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
    rows_key: Option<RowsKey>,
    /// The view's area, how far the bookcase is scrolled down and what the last frame drew; the boards in view.
    map: HitMap<Hit>,
    boards: Vec<BoardInView>,
    hover: Hover<Spot>,
    /// The keyboard's volume, the volume a Shift click extends from (with its path: the shelves may change before
    /// the next click), and the list's cursor item it last followed.
    picks: Picks<Spot, Shown>,
    /// Scroll the cursor's board into view in the next frame.
    reveal: bool,
    /// What a drag is over (a shelf by its plate, or a box), and the press waiting for its release.
    drops: DropState<Spot, input::Press>,
}

/// What [`Shelved`] is taken from: the shown items, and whether subfolders get shelves.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct ShelvedKey {
    stamp: ViewStamp,
    sub_shelves: bool,
}

/// What the first shelf's rows are made for: its items, their sizes (the content's version) and the width the
/// volumes have.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct RowsKey {
    pub(crate) shelved: Option<ShelvedKey>,
    pub(crate) content: u64,
    pub(crate) room: f32,
}

/// The first shelf's items (list items in shelf order) and their volumes, and the subfolders (one shelf each, list
/// items).
#[derive(Default)]
pub(crate) struct Shelved {
    pub(crate) files: Vec<ItemIx>,
    pub(crate) volumes: Vec<Volume>,
    pub(crate) dirs: Vec<ItemIx>,
}

impl Shelved {
    /// The subfolder (a list item) shelf `s` is of.
    pub(crate) fn dir(&self, s: SubShelf) -> Option<ItemIx> {
        self.dirs.get(s.index()).copied()
    }
}

impl Library {
    /// Whether subfolders get shelves of their own (a folder on this computer, not search results).
    pub(crate) fn local(&self, vcx: &ViewRead<'_>) -> bool {
        vcx.feed() == Feed::Disk
    }

    /// What the first shelf's items and the subfolders are taken from now.
    pub(crate) fn shelved_key(&self, vcx: &ViewRead<'_>) -> ShelvedKey {
        ShelvedKey { stamp: vcx.core.view_stamp(), sub_shelves: self.local(vcx) }
    }

    /// The tooltip to show: the hovered piece on screen. None once the list changed after the last paint: the
    /// piece's indices belong to the old items.
    pub(crate) fn tip_spot(&self, vcx: &ViewRead<'_>) -> Option<TipAt> {
        let current = self.shelved(vcx).is_some();
        let (rect, spot) = self.hover.tip().filter(|_| vcx.core.mode() == crate::MODE && current)?;
        Some(TipAt { rect, spot })
    }

    /// The first shelf's items and the subfolders, while they were taken from the list as it is now; `None` between
    /// a change and the next paint.
    pub(crate) fn shelved(&self, vcx: &ViewRead<'_>) -> Option<&Shelved> {
        self.shelved.get(self.shelved_key(vcx))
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
    pub(crate) fn folders_changed(&mut self, vcx: &mut ViewMut<'_>, folders: &[ItemPath]) {
        let Some(root) = self.shelves.root().map(PathBuf::from) else { return };
        let case = vcx.host().path_case();
        let mut any = false;
        for f in folders.iter().filter_map(ItemPath::local) {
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
        let colors = &vcx.host().prefs(cx).folder_colors;
        self.shelves.follow_settings(vcx.core.shown().show_hidden(), vcx.core.folder(), colors);
        self.follow_cursor(vcx);
    }

    /// The first shelf's items and the subfolders, again after the list changed.
    fn sync_items(&mut self, vcx: &mut ViewMut<'_>) {
        let key = self.shelved_key(&vcx.read());
        let local = key.sub_shelves;
        let Some(sh) = self.shelved.rebuild(key) else { return };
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

    /// The shelf of subfolder shelf `s`, read.
    fn shelf(&self, vcx: &ViewRead<'_>, s: SubShelf) -> Option<&ReadShelf> {
        let item = self.shelved(vcx)?.dir(s)?;
        self.shelves.get(vcx.core.listing().os_name(item))?.read()
    }

    /// The folder `shelf` stands for.
    fn shelf_path(&self, vcx: &ViewRead<'_>, shelf: Shelf) -> Option<PathBuf> {
        match shelf {
            Shelf::Own => Some(vcx.core.folder().to_path_buf()),
            Shelf::Sub(s) => Some(vcx.item_location(self.shelved(vcx)?.dir(s)?)?.to_path_buf()),
        }
    }

    /// The folder of `shelf` on this computer (for the e-books' covers); `None` where the shown folder is not one.
    fn local_shelf<'v>(&self, vcx: &'v ViewRead<'_>, shelf: Shelf) -> Option<std::borrow::Cow<'v, LocalPath>> {
        match shelf {
            Shelf::Own => vcx.core.local_folder().map(std::borrow::Cow::Borrowed),
            Shelf::Sub(s) => vcx.local_item(self.shelved(vcx)?.dir(s)?).map(|i| std::borrow::Cow::Owned(i.path())),
        }
    }
}
