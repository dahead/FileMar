//! Throwing files away in the platformer view, from anywhere in the level: the backpack's files (else the selection,
//! else what the character stands at) go to the system trash as an undoable job, never deleted for good; the window's
//! Delete command does the same here. A worker first asks the platform whether the trash takes them and counts them
//! (`filemar_fs::transfer::measure_discard`); many files or much data are asked about first, and where the trash cannot
//! take them (a server, an archive, a drive without a trash, more than the trash holds) nothing happens and a message
//! points to the classic view.

use super::backpack::Backpack;
use filemar_fs::control::Control;
use filemar_fs::listing::ItemIx;
use filemar_fs::path::Place;
use filemar_fs::path::{ItemAccess, ItemLocation, LocalPath};
use filemar_fs::transfer::{self, Measured, TrashRoom};
use filemar_view::view_cx::ViewEvent;
use filemar_view::view_cx::{ViewMut, ViewRead};

/// Files that went to the trash: how many, and whether the user is asked first (the window asks; nothing went yet).
/// Worded by the HUD.
pub(crate) struct Thrown {
    pub(crate) count: usize,
    pub(crate) asked: bool,
}

/// Why nothing is thrown away. Worded by the HUD.
pub(crate) enum DiscardRefusal {
    Nothing,
    /// The files' drive (or server) has no trash.
    NoTrash,
    /// More than the trash holds.
    TooLarge,
    /// Some files lie in an archive (or on a server): nothing can be removed from there.
    Archive,
}

/// Where the files to throw away were taken from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DiscardFrom {
    /// The backpack: the files leave it once they are thrown away.
    Backpack,
    /// The shown folder (the selection or the item stood at).
    Folder,
}

/// What the worker found out about files to throw away.
pub(crate) struct Checked {
    paths: Vec<LocalPath>,
    /// The least room the trash has for them.
    room: TrashRoom,
    measured: Measured,
    from: DiscardFrom,
}

impl Backpack {
    /// The throw-away key and command: the backpack's files, else the selection, else `focus` (the files of the item
    /// stood at). Returns why nothing happens, if nothing does.
    pub(crate) fn discard(&mut self, vcx: &mut ViewMut<'_>, focus: Vec<ItemIx>) -> Option<DiscardRefusal> {
        if !self.carried.is_empty() {
            let paths = self.carried.files().to_vec();
            return self.throw_away(vcx, paths, DiscardFrom::Backpack, self.carried.access());
        }
        let mut items: Vec<ItemIx> = vcx.core.sel().in_order(vcx.core.shown().view()).collect();
        if items.is_empty() {
            items = focus;
        }
        let paths = items.iter().filter_map(|&i| vcx.item_location(i)).collect();
        let access = ItemAccess::removable_if(vcx.core.place_is(Place::items_removable));
        self.throw_away(vcx, paths, DiscardFrom::Folder, access)
    }

    /// Whether the view has something to throw away (`focus`: the character stands at an item).
    pub(crate) fn can_discard(&self, vcx: &ViewRead<'_>, focus: bool) -> bool {
        vcx.core.mode() == crate::MODE && (!self.carried.is_empty() || vcx.core.sel().count() > 0 || focus)
    }

    /// Throws `files` (taken from `from`, where `access` says whether anything can be removed) away once a worker
    /// checked them; returns why nothing happens, if nothing does.
    fn throw_away(
        &mut self,
        vcx: &mut ViewMut<'_>,
        files: Vec<ItemLocation>,
        from: DiscardFrom,
        access: ItemAccess,
    ) -> Option<DiscardRefusal> {
        if files.is_empty() {
            return Some(DiscardRefusal::Nothing);
        }
        // Only files on this computer go to its trash (not those on a server or inside an archive).
        let paths: Vec<LocalPath> = files.iter().filter_map(|f| f.local().cloned()).collect();
        if access == ItemAccess::ReadOnly || paths.len() < files.len() {
            return Some(DiscardRefusal::Archive);
        }
        if let Some(old) = self.discarding.replace(Control::new()) {
            old.cancel();
        }
        let control = self.discarding.clone().unwrap_or_default();
        let (send, platform) = (vcx.core.view_sender(super::ID), filemar_platform::current());
        let started = filemar_ui_base::worker::spawn("plat-trash", move || {
            let room = transfer::discard_room(&paths, |p| platform.trash_bin().trash_room(p));
            let measured = match room {
                TrashRoom::NoTrash => Measured::default(),
                room => transfer::measure_discard(&paths, room, &control),
            };
            if !control.is_cancelled() {
                let checked = Box::new(Checked { paths, room, measured, from });
                send.send(super::PlatMsg::Trash(checked));
            }
        });
        if !started {
            self.discarding = None;
        }
        None
    }

    /// The worker's answer: the files go to the trash (after a question for many), or why not.
    pub(crate) fn trash_checked(&mut self, vcx: &mut ViewMut<'_>, c: Checked) -> Result<Thrown, DiscardRefusal> {
        self.discarding = None;
        if c.room == TrashRoom::NoTrash {
            return Err(DiscardRefusal::NoTrash);
        }
        if !c.room.takes(c.measured.bytes) {
            return Err(DiscardRefusal::TooLarge);
        }
        match c.from {
            DiscardFrom::Backpack => self.carried.let_go_of(|f| f.local().is_some_and(|p| c.paths.contains(p))),
            DiscardFrom::Folder => {}
        }
        let count = c.paths.len();
        let ask = c.measured.ask().then_some(c.measured);
        vcx.emit(ViewEvent::Trash { paths: c.paths, ask });
        Ok(Thrown { count, asked: ask.is_some() })
    }
}
